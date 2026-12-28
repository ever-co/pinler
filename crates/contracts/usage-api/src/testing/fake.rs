// SPDX-License-Identifier: Apache-2.0
//! `usage` without a database: the months and limits come from a file.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_test_utils::FakeTransaction;
use serde::Deserialize;

use crate::{LARGEST_UNITS, MonthView, Reserve, Usage};

/// The file of the built-in fake.
pub const SAMPLE: &str = include_str!("../../fixtures/usage.json");

/// What the file says.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    #[serde(default, rename = "about")]
    _about: String,
    month: String,
    #[serde(default)]
    limits: BTreeMap<String, u64>,
    #[serde(default)]
    used: Vec<Used>,
}

/// The counts of a workspace at the start.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Used {
    workspace: WorkspaceId,
    metered_runs: u64,
    additional_units: u64,
}

#[derive(Debug)]
struct State {
    month: String,
    limits: BTreeMap<String, u64>,
    used: BTreeMap<WorkspaceId, (u64, u64)>,
    asked: Vec<String>,
}

impl State {
    /// The limit of a workspace: its own, else the one for every workspace, `*`.
    fn limit(&self, workspace: WorkspaceId) -> Option<u64> {
        let own = self.limits.get(&workspace.to_string());
        own.or_else(|| self.limits.get("*")).copied()
    }

    fn view(&self, workspace: WorkspaceId) -> MonthView {
        let (runs, additional) = self.used.get(&workspace).copied().unwrap_or_default();
        MonthView::of(&self.month, runs, additional, self.limit(workspace))
    }
}

/// The service of `usage` read from a file. A copy shares the same months.
#[derive(Debug, Clone)]
pub struct FakeUsage(Arc<Mutex<State>>);

impl FakeUsage {
    /// The fake a file describes: the month, the limits by workspace id or `*`, and what each workspace used.
    ///
    /// # Errors
    ///
    /// When the file is no description of the months.
    pub fn from_file(text: &str) -> Result<Self, String> {
        let fixture: Fixture = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let used = fixture.used.into_iter();
        let used = used.map(|one| (one.workspace, (one.metered_runs, one.additional_units)));
        let state = State {
            month: fixture.month,
            limits: fixture.limits,
            used: used.collect(),
            asked: Vec::new(),
        };
        Ok(Self(Arc::new(Mutex::new(state))))
    }

    /// The built-in fake.
    ///
    /// # Errors
    ///
    /// Never for the file of this crate, which its tests show.
    pub fn sample() -> Result<Self, String> {
        Self::from_file(SAMPLE)
    }

    /// What was asked, one line each: the operation, the workspace, the units.
    #[must_use]
    pub fn asked(&self) -> Vec<String> {
        self.state().asked.clone()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl Usage for FakeUsage {
    async fn month(&self, call: &Call, _: Nothing) -> Answer<MonthView> {
        let workspace = call.scope()?.workspace();
        let mut state = self.state();
        state.asked.push(format!("month {workspace}"));
        Ok(state.view(workspace))
    }

    async fn reserve(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        reserve: Reserve,
    ) -> Answer<bool> {
        let workspace = call.scope()?.workspace();
        reserve.check()?;
        let mut state = self.state();
        state
            .asked
            .push(format!("reserve {workspace} {}", reserve.units));
        let limit = state.limit(workspace).unwrap_or(LARGEST_UNITS);
        let before = state.used.get(&workspace).copied().unwrap_or_default();
        let reserved = before.0.saturating_add(before.1);
        if reserved.saturating_add(reserve.units) > limit {
            return Ok(false);
        }
        let after = (before.0 + 1, before.1 + reserve.units - 1);
        state.used.insert(workspace, after);
        let shared = Arc::clone(&self.0);
        FakeTransaction::on_undo(transaction, move || {
            let mut state = shared.lock().unwrap_or_else(PoisonError::into_inner);
            state.used.insert(workspace, before);
        });
        Ok(true)
    }
}
