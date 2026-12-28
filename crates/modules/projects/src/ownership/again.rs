// SPDX-License-Identifier: Apache-2.0
//! A proof that nobody asks about is looked at again after a week, so one that was taken away ends by itself. A task of
//! the server finds the proofs that are due in any workspace and queues one job for each.

use std::time::Duration as Every;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::{JobKind, TaskName};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::DbErr;
use ever_pinler_http::ApiError;
use ever_pinler_jobs::{IntervalTask, Job, JobDecl, JobError, JobHandler, NewJob, TaskHandler};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;

use super::Ownership;
use crate::store::proofs::{self, Due, SOONER};

const LOOK_AGAIN: JobKind = JobKind::from_static("look-again");
/// How often the server asks which proofs are due.
const EVERY: Every = Every::from_hours(1);
/// How long one look may run: the site has a minute to answer.
const LONGEST: Every = Every::from_secs(90);
/// What the log says about a proof that has to wait for the next turn.
const NOT_QUEUED: &str =
    "A proof of a site could not be queued for its next look. It is tried again in an hour.";

/// The task that finds the proofs that are due.
pub(crate) fn task() -> IntervalTask<ModuleContext> {
    let name = TaskName::from_static("site-proofs");
    IntervalTask::new(name, EVERY, FindDue)
}

/// The job that looks at one site.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(LOOK_AGAIN, LookAgain).limit(LONGEST)
}

struct FindDue;

#[async_trait]
impl TaskHandler<ModuleContext> for FindDue {
    async fn run(&self, cx: &ModuleContext) -> Result<(), JobError> {
        let txn = cx.db().plain_txn().await?;
        let due = proofs::due(&txn, cx.now()).await?;
        txn.commit().await?;
        for one in due {
            if let Err(error) = queue(cx, one).await {
                tracing::warn!(%error, "{NOT_QUEUED}");
            }
        }
        Ok(())
    }
}

/// Queues the look at one site. Until it says when the next one is, that is tomorrow, so a look that never came to its
/// end is made up for and keeps no other site waiting.
async fn queue(cx: &ModuleContext, due: Due) -> Result<(), DbErr> {
    let id = due.project.uuid();
    let once = format!("{id}:{}", due.since.unix_timestamp());
    let txn = cx.txn(&TenantScope::for_workspace(due.workspace)).await?;
    proofs::look_again(&txn, due.project, Some(cx.now() + SOONER)).await?;
    let job = NewJob::about(LOOK_AGAIN, id).key(once);
    cx.jobs().add(&txn, job).await?;
    txn.commit().await
}

struct LookAgain;

#[async_trait]
impl JobHandler<ModuleContext> for LookAgain {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, project) = (job.scope()?, ProjectId::from(job.record()?));
        // A workspace that is gone takes its projects with it.
        let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
            return Ok(());
        };
        let looked = Ownership::of(cx, &workspace).check(project).await;
        looked.map(drop).or_else(not_looked)
    }
}

/// A project that is gone needs no look, and one that somebody checked this minute has just had it.
fn not_looked(error: ApiError) -> Result<(), JobError> {
    if error.problem.status < 500 {
        return Ok(());
    }
    Err(JobError::retry(error.log.unwrap_or(error.problem.message)))
}
