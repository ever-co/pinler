// SPDX-License-Identifier: Apache-2.0
//! The counting of the days of a project. A day is marked when one of its samples ends or one of its answers is read,
//! and counted again within a minute, however many of them there were. The planning of a project marks the day and the
//! one before on every turn, for the samples that never asked: late, skipped or failed. A day whose answers left,
//! all or some of them, keeps the figures it has: whoever marks it, the mark is dropped.

use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::JobKind;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::{Job, JobDecl, JobError, JobHandler, NewJob};
use ever_pinler_module_api::ModuleContext;
use time::Date;
use uuid::Uuid;

use crate::domain::days::count;
use crate::reading_pages::read_pages;
use crate::retiring::watch;
use crate::store::days::{Writing, counted, mark_stale, material, next_stale, write};
use crate::store::retention::retention_of;
use crate::watching::watch_figures;

pub(crate) const SUMMARISE: JobKind = JobKind::from_static("count-days");
/// A turn counts up to this many days, each in its own transaction.
const MOST_DAYS: usize = 31;
const LONGEST: Duration = Duration::from_secs(300);
/// How long the marks of a day gather before it is counted.
const GATHER: time::Duration = time::Duration::MINUTE;
const MORE_DAYS: &str = "the next days to count";

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(SUMMARISE, CountDays)
        .limit(LONGEST)
        .also_on_a_demo()
}

/// Has these days of a project counted again within a minute, inside the transaction that changed them.
pub(crate) async fn count_again(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: Uuid,
    days: impl IntoIterator<Item = Date>,
) -> Result<(), DbErr> {
    let now = cx.now();
    mark_stale(txn, cx.ids(), project, days, now).await?;
    let job = NewJob::about(SUMMARISE, project)
        .key(project.to_string())
        .at(now + GATHER);
    cx.jobs().add(txn, job).await?;
    Ok(())
}

/// One turn of the counting of one project.
pub(crate) struct CountDays;

#[async_trait]
impl JobHandler<ModuleContext> for CountDays {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, project) = (job.scope()?, job.record()?);
        for _ in 0..MOST_DAYS {
            let txn = cx.txn(&scope).await?;
            let Some(marked) = next_stale(&txn, project).await? else {
                return Ok(());
            };
            let now = cx.now();
            let day = marked.day;
            if retention_of(&txn, project)
                .await?
                .and_then(|row| row.removed_through)
                .is_some_and(|closed| day <= closed)
            {
                counted(&txn, &marked).await?;
                txn.commit().await?;
                continue;
            }
            let found = material(&txn, project, day, now).await?;
            let counts = count(&found.samples, &found.answers, found.brand);
            let to = Writing {
                txn: &txn,
                ids: cx.ids(),
                project,
                day,
                now,
            };
            write(&to, counts).await?;
            counted(&txn, &marked).await?;
            watch(cx, &txn, project).await?;
            watch_figures(cx, &txn, project).await?;
            read_pages(cx, &txn).await?;
            txn.commit().await?;
        }
        Err(JobError::not_now(MORE_DAYS, Duration::ZERO))
    }
}
