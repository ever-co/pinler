// SPDX-License-Identifier: Apache-2.0
//! `alerts` without a database: the rules of every workspace come from a file.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use serde::Deserialize;

use crate::{AlertKind, AlertRules, ProjectId, WatchedProject, WorkspaceId, check_installation};

/// The file of the built-in fake.
pub const SAMPLE: &str = include_str!("../../fixtures/rules.json");

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    workspace: WorkspaceId,
    project: ProjectId,
    kind: AlertKind,
    #[serde(rename = "channel")]
    _channel: String,
    enabled: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    #[serde(default, rename = "about")]
    _about: String,
    rules: Vec<Rule>,
}

#[derive(Debug)]
struct State {
    rules: Vec<Rule>,
    asked: Vec<String>,
}

/// The service of `alerts` read from a file. A copy shares the same rules.
#[derive(Debug, Clone)]
pub struct FakeAlertRules(Arc<Mutex<State>>);

impl FakeAlertRules {
    /// The fake a file describes: the rules of every workspace, each with its project, kind, channel and state.
    ///
    /// # Errors
    ///
    /// When the file is no description of rules.
    pub fn from_file(text: &str) -> Result<Self, String> {
        let fixture: Fixture = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let state = State {
            rules: fixture.rules,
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

    /// Pauses or resumes every rule of a project for a kind, as a person does on the page of alerts.
    pub fn set_enabled(&self, project: ProjectId, kind: &AlertKind, enabled: bool) {
        let mut state = self.state();
        let rules = state.rules.iter_mut();
        let matching = rules.filter(|rule| rule.project == project && &rule.kind == kind);
        matching.for_each(|rule| rule.enabled = enabled);
    }

    /// What was asked, one line each: the operation and the kind.
    #[must_use]
    pub fn asked(&self) -> Vec<String> {
        self.state().asked.clone()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl AlertRules for FakeAlertRules {
    async fn projects_with_enabled(
        &self,
        call: &Call,
        kind: AlertKind,
    ) -> Answer<Vec<WatchedProject>> {
        check_installation(call)?;
        let mut state = self.state();
        state.asked.push(format!("projects-with-enabled {kind}"));
        let enabled = state
            .rules
            .iter()
            .filter(|rule| rule.enabled && rule.kind == kind);
        let watched = enabled.map(|rule| WatchedProject {
            workspace: rule.workspace,
            project: rule.project,
        });
        let once: BTreeSet<WatchedProject> = watched.collect();
        Ok(once.into_iter().collect())
    }
}
