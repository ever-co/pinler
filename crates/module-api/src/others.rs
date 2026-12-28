// SPDX-License-Identifier: Apache-2.0
//! What other modules declared, run for whoever asks.
//!
//! A module declares what others may show or fill: the records that wait for a person, its records as one line, its work
//! that goes on by itself. Each of them runs in the context of the module that declared it. Whoever asks gets the answer
//! and never that context, so a module reaches another one through its services and its declarations and in no other way.

use std::sync::Arc;
use std::time::Duration;

use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiError, ApiResult};

use crate::context::ModuleContext;
use crate::directory::Unavailable;
use crate::module::Module;

/// How long one step of another module may take in the transaction of whoever asks.
const STEP_WAIT: Duration = Duration::from_secs(15);

/// How long another module may take to read what it declared.
const READ_WAIT: Duration = Duration::from_secs(2);

/// A module that runs, with what it works with. Only the host makes one, and only this crate opens it.
#[derive(Clone)]
pub struct Neighbour {
    pub(crate) module: Arc<dyn Module>,
    pub(crate) cx: ModuleContext,
    pub(crate) on: bool,
}

impl Neighbour {
    /// This module with its own context, and whether it is on for the workspace that is asked about.
    #[must_use]
    pub const fn new(module: Arc<dyn Module>, cx: ModuleContext, on: bool) -> Self {
        Self { module, cx, on }
    }

    /// What it reads for whoever asks: in time, and while it is on. A failure is for the log and stops no other module.
    pub(crate) async fn read<T>(
        &self,
        step: impl Future<Output = ApiResult<T>>,
    ) -> Result<T, Unavailable> {
        if !self.on {
            return Err(Unavailable::SwitchedOff);
        }
        let ended = tokio::time::timeout(READ_WAIT, step).await;
        let answer = ended.map_err(|_| too_slow(READ_WAIT))?;
        answer.map_err(refused)
    }
}

/// What another module gave, up to a number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lines<T> {
    /// In the order of that module.
    pub lines: Vec<T>,
    /// Whether it had more than that number. The page says so.
    pub cut: bool,
}

impl<T> Lines<T> {
    pub(crate) fn up_to(most: usize, mut lines: Vec<T>) -> Self {
        let cut = lines.len() > most;
        lines.truncate(most);
        Self { lines, cut }
    }
}

impl std::fmt::Debug for Neighbour {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "Neighbour({}, on: {})",
            self.module.id(),
            self.on
        )
    }
}

impl ModuleContext {
    /// Every module that runs, in the order of the host.
    pub(crate) async fn neighbours(
        &self,
        scope: &TenantScope,
    ) -> Result<Vec<Neighbour>, Unavailable> {
        self.directory().neighbours(scope).await
    }

    /// One module, while it is on for this workspace.
    pub(crate) async fn neighbour(
        &self,
        scope: &TenantScope,
        module: &str,
    ) -> Result<Neighbour, Unavailable> {
        let found = self.neighbours(scope).await?.into_iter();
        let mut found = found.filter(|one| one.module.id().as_str() == module);
        let neighbour = found.next().ok_or(Unavailable::NotInstalled)?;
        neighbour
            .on
            .then_some(neighbour)
            .ok_or(Unavailable::SwitchedOff)
    }
}

/// Waits for a step of another module that works in the transaction of whoever asks. After a step that took too long that
/// transaction is undone by its owner, as after every other failure.
pub(crate) async fn in_time<T, E>(step: impl Future<Output = Result<T, E>>) -> Result<T, E>
where
    E: From<Unavailable>,
{
    let ended = tokio::time::timeout(STEP_WAIT, step).await;
    ended.unwrap_or_else(|_| Err(too_slow(STEP_WAIT).into()))
}

/// What another module answered in place of what it was asked for, for the log.
fn refused(error: ApiError) -> Unavailable {
    let ApiError { problem, log, .. } = error;
    Unavailable::failed(log.unwrap_or(problem.message))
}

/// Nothing came in this time.
fn too_slow(wait: Duration) -> Unavailable {
    Unavailable::failed(format!("no answer in {} seconds", wait.as_secs()))
}
