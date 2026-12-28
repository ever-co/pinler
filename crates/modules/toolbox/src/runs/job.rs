// SPDX-License-Identifier: Apache-2.0
//! The jobs of the runs: the one that makes a call, once; the one that asks about long work until it is done; the one that
//! ends a run nobody goes on with; and the one that erases runs whose time is over.

use std::borrow::Cow;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::CallError;
use ever_pinler_core::name::JobKind;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, NewJob, RetrySchedule};
use ever_pinler_module_api::{ModuleContext, Resume};
use sea_orm::prelude::Uuid;
use time::OffsetDateTime;

use super::calls::{
    After, Going, LONGEST_CALL_SECONDS, Next, SAVING, Then, make, next_call, written_once,
};
use super::table::Model;
use super::{NOT_STARTED, STOPPED_CODE, deadline, is_working, stop, store, work};

const RUN_TOOL: JobKind = JobKind::from_static("run-tool");
const ASK_ABOUT_WORK: JobKind = JobKind::from_static("ask-about-work");
const ERASE_RUNS: JobKind = JobKind::from_static("erase-runs");
const END_LOST_RUN: JobKind = JobKind::from_static("end-lost-run");
/// The longest a job with a call takes: the call, then writing its answer while the database is away, and a little more.
const LONGEST_JOB: Duration = Duration::from_secs(LONGEST_CALL_SECONDS + SAVING.as_secs() + 2 * 60);
/// A question about work that got no answer is asked again soon: it changes nothing.
const ASK_AGAIN: [Duration; 3] = [
    Duration::from_secs(30),
    Duration::from_secs(120),
    Duration::from_secs(600),
];
/// How long a caller waits while a run of a job asks one tool after another.
pub(super) const WAIT_FOR_TOOLS: time::Duration = time::Duration::seconds(20);
/// A run made while its caller waits is looked at once this long after its last call had to end: its answer may be
/// offered to the database until then.
const LOST_AFTER: time::Duration = time::Duration::seconds(11 * 60);
/// How long a job waits before it asks the database again, and for how long in all.
const NOT_YET: Duration = Duration::from_secs(30);
const PATIENCE: time::Duration = time::Duration::DAY;
const STOPPED: &str = "The run stopped while its call was going on, so whether the service did the work is not known. It was not started again, because the service may have counted it.";
const NEVER_ASKED: &str = "The run stopped before this tool was asked. Run it again.";

/// The kinds of job.
pub(crate) fn declared() -> Vec<JobDecl<ModuleContext>> {
    vec![
        JobDecl::new(RUN_TOOL, RunTool)
            .retry(RetrySchedule::NEVER)
            .spends_money()
            .limit(LONGEST_JOB),
        JobDecl::new(ASK_ABOUT_WORK, AskAboutWork)
            .retry(RetrySchedule(Cow::Borrowed(&ASK_AGAIN)))
            .limit(LONGEST_JOB),
        JobDecl::new(ERASE_RUNS, EraseRuns).also_on_a_demo(),
        JobDecl::new(END_LOST_RUN, EndLostRun)
            .retry(RetrySchedule(Cow::Borrowed(&ASK_AGAIN)))
            .also_on_a_demo(),
        crate::recipes::declared(),
    ]
}

/// The job that erases the runs of a workspace once their time is over: one a day at most, at the midnight after the
/// run's time ends.
pub(crate) fn to_erase(run: &Model) -> NewJob {
    to_erase_at(run.workspace_id, run.keep_until)
}

/// The job that erases what a workspace keeps until this moment, the midnight after it.
pub(crate) fn to_erase_at(workspace: Uuid, keep_until: OffsetDateTime) -> NewJob {
    let day = keep_until.to_offset(time::UtcOffset::UTC).date();
    let after = day.next_day().unwrap_or(day).midnight().assume_utc();
    let key = format!("erase:{workspace}:{day}");
    NewJob::about(ERASE_RUNS, workspace).key(key).at(after)
}

/// The job that ends a run made while its caller waits, when the server went away before its end was written: once its
/// calls must have ended, a run still working with no job behind it stops. It is queued with the run, and taken back when
/// a job takes the run over.
pub(crate) fn to_end_if_lost(run: &Model, longest: u64) -> NewJob {
    let at = deadline(longest, run.started_at) + WAIT_FOR_TOOLS + LOST_AFTER;
    NewJob::about(END_LOST_RUN, run.id)
        .key(format!("lost:{}", run.id))
        .at(at)
}

/// Takes back the job that ends a run nobody goes on with, because another job goes on with it from now on.
pub(super) async fn withdraw_lost(
    cx: &ModuleContext,
    txn: &TenantTxn,
    run: Uuid,
) -> Result<(), DbErr> {
    let withdrawn = cx.jobs().withdraw(txn, &END_LOST_RUN, run).await;
    withdrawn.map(drop)
}

/// The job that makes the next call of a run. Each tool a run asks has its own job.
pub(crate) fn to_run(run: &Model) -> NewJob {
    let attempt = run.tried.as_array().map_or(0, Vec::len);
    NewJob::about(RUN_TOOL, run.id).key(format!("{}:{attempt}", run.id))
}

/// The job that asks about the work of a run at a moment.
pub(super) fn to_ask(run: &Model, at: OffsetDateTime) -> NewJob {
    NewJob::about(ASK_ABOUT_WORK, run.id).at(at)
}

/// The run a job is about, while it is still going, with its workspace.
async fn working_run(
    cx: &ModuleContext,
    job: &Job,
) -> Result<Option<(Workspace, Model)>, JobError> {
    let scope = job.scope()?;
    let Some(run) = present_run(cx, &scope, job).await? else {
        return Ok(None);
    };
    let workspace = cx.workspaces().get(scope.workspace()).await?;
    Ok(workspace.map(|workspace| (workspace, run)))
}

async fn present_run(
    cx: &ModuleContext,
    scope: &TenantScope,
    job: &Job,
) -> Result<Option<Model>, JobError> {
    let txn = cx.txn(scope).await?;
    let run = store::find(&txn, job.record()?).await?;
    // The service may take its time, so no connection waits with us.
    txn.rollback().await?;
    Ok(run.filter(is_working))
}

struct RunTool;

impl RunTool {
    /// Everything that comes before the call. Nothing was paid when it fails.
    async fn before(cx: &ModuleContext, job: &Job) -> Result<Option<(Workspace, Next)>, JobError> {
        let Some((workspace, run)) = working_run(cx, job).await? else {
            return Ok(None);
        };
        let going = Going {
            cx,
            workspace: &workspace,
        };
        let next = Box::pin(next_call(going, run, None)).await?;
        Ok(Some((workspace, next)))
    }
}

#[async_trait]
impl JobHandler<ModuleContext> for RunTool {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let next = match Box::pin(Self::before(cx, job)).await {
            Err(JobError::Database(log)) => return Err(not_yet(cx, job, log)),
            next => next?,
        };
        match next {
            Some((workspace, Next::Call(making))) => {
                let going = Going {
                    cx,
                    workspace: &workspace,
                };
                Box::pin(make(going, *making, Then::Queue)).await?;
                Ok(())
            }
            Some((_, Next::None(run))) if run.is_asking => {
                let log = "a call of this run was out already";
                Err(JobError::Permanent(log.to_owned()))
            }
            _ => Ok(()),
        }
    }

    async fn ended(&self, cx: &ModuleContext, job: &Job, _: &JobEnd) -> Result<(), JobError> {
        end_unfinished(cx, job).await
    }
}

/// A job that found no database before its call comes back later: nothing was paid. After a day it gives up.
fn not_yet(cx: &ModuleContext, job: &Job, log: String) -> JobError {
    if cx.now() - job.queued_at > PATIENCE {
        return JobError::Permanent(log);
    }
    JobError::not_now(log, NOT_YET)
}

struct AskAboutWork;

#[async_trait]
impl JobHandler<ModuleContext> for AskAboutWork {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let run = working_run(cx, job).await?;
        if let Some((workspace, run)) = run.filter(|(_, run)| run.work.is_some()) {
            work::ask(cx, &workspace, run).await?;
        }
        Ok(())
    }

    async fn ended(&self, cx: &ModuleContext, job: &Job, _: &JobEnd) -> Result<(), JobError> {
        let run = present_run(cx, &job.scope()?, job).await?;
        if let Some(run) = run.filter(|run| run.work.is_some()) {
            work::ask_anew(cx, run).await?;
        }
        Ok(())
    }
}

struct EndLostRun;

#[async_trait]
impl JobHandler<ModuleContext> for EndLostRun {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        match end_unfinished(cx, job).await {
            Err(JobError::Database(log)) => Err(JobError::not_now(log, NOT_YET)),
            ended => ended,
        }
    }
}

/// Queues the job that erases again after the module was off, once for everything whose time ended in the meantime. The
/// jobs of later days still wait.
pub(crate) struct BeginAgain;

#[async_trait]
impl Resume for BeginAgain {
    async fn resume(&self, cx: &ModuleContext, txn: &TenantTxn) -> Result<(), JobError> {
        let now = cx.now();
        if store::has_ended(txn, now).await? || crate::recipes::has_ended(txn, now).await? {
            let workspace = txn.scope().workspace().uuid();
            cx.jobs().add(txn, to_erase_at(workspace, now)).await?;
        }
        Ok(())
    }
}

struct EraseRuns;

#[async_trait]
impl JobHandler<ModuleContext> for EraseRuns {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let txn = cx.txn(&job.scope()?).await?;
        store::erase_ended(&txn, cx.now()).await?;
        crate::recipes::erase_ended(&txn, cx.now()).await?;
        txn.commit().await?;
        Ok(())
    }
}

/// Ends a run nobody goes on with. When a call of it was out, nobody knows whether the service did the work; otherwise
/// the service was not asked. Long work has its own job.
async fn end_unfinished(cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
    let run = present_run(cx, &job.scope()?, job).await?;
    let Some(mut run) = run.filter(|run| run.work.is_none()) else {
        return Ok(());
    };
    let error = if run.is_asking {
        CallError::permanent(STOPPED_CODE, "the run stopped while its call was out").person(STOPPED)
    } else {
        CallError::permanent(NOT_STARTED, "the run stopped before its call").person(NEVER_ASKED)
    };
    stop(&mut run, &error, cx.now());
    written_once(cx, &run, After::Nothing).await?;
    Ok(())
}
