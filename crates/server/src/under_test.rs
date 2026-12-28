// SPDX-License-Identifier: Apache-2.0
//! A server whose time a test sets and whose work a test starts. Only a build for tests has this file.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::env::{Env, EnvVar, Source};
use ever_pinler_jobs::Worker;
use ever_pinler_test_controls::{ControlledClock, DueWork, TestControls};

use crate::background::Jobs;
use crate::config::Config;
use crate::parts::ServerParts;
use crate::product::read;
use crate::running::StartError;

/// Without it the server has no controls, though it was built for tests.
const SECRET: &str = "PINLER_TEST_CONTROLS_SECRET";

/// Gives the server a clock that a test moves, when its environment holds a secret for that.
pub(crate) fn with_its_own_time<S: Source>(
    parts: ServerParts,
    config: &Config,
    env: &Env<S>,
) -> Result<ServerParts, StartError> {
    let variable = EnvVar::optional(SECRET, "Lets a test set the time of this server").secret();
    let secret = read(env, &[variable], |read| Ok(read.secret(SECRET).cloned()))?;
    let Some(secret) = secret else {
        return Ok(parts);
    };
    if config.listen.private.is_none() {
        let reason = format!("{SECRET} needs PINLER_PRIVATE_PORT, where the controls answer.");
        return Err(StartError::Parts(reason));
    }
    tracing::warn!("a test can set the time of this server");
    let clock = Arc::new(ControlledClock::default());
    let controls = TestControls::new(secret, clock.clone());
    Ok(ServerParts {
        clock,
        controls: Some(controls),
        ..parts
    })
}

/// Lets the test run the tasks and the jobs that are due.
pub(crate) fn with_its_work(parts: ServerParts, jobs: &Jobs) -> ServerParts {
    let Jobs(worker) = jobs;
    let controls = parts.controls.map(|controls| {
        let tasks = Arc::new(DueTasks(worker.clone()));
        controls.with(tasks).with(Arc::new(DueJobs(worker.clone())))
    });
    ServerParts { controls, ..parts }
}

struct DueTasks(Arc<Worker>);

#[async_trait]
impl DueWork for DueTasks {
    fn name(&self) -> &'static str {
        "tasks"
    }

    async fn run_due(&self) -> Result<Vec<String>, String> {
        let ran = self.0.run_due_tasks_by_name().await;
        ran.map_err(|error| error.to_string())
    }
}

struct DueJobs(Arc<Worker>);

#[async_trait]
impl DueWork for DueJobs {
    fn name(&self) -> &'static str {
        "jobs"
    }

    async fn run_due(&self) -> Result<Vec<String>, String> {
        let ran = self.0.run_due_jobs_by_name().await;
        ran.map_err(|error| error.to_string())
    }
}
