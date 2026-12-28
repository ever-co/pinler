// SPDX-License-Identifier: Apache-2.0
//! The answers of a project leave when they were kept for the months its owner chose, or the operator for owners who chose
//! nothing; the counts of their days stay. Without months nothing leaves. One job a project looks once a day. It tells
//! the owner two weeks before answers leave, and on their day it first lets each of them be read and every day of theirs
//! be counted, then closes those days and removes the answers in batches. It ends when the project has no answers; the
//! next count of a day starts it again.

use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::{AuditType, JobKind};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_events::{AuditDecl, AuditEntry, Door};
use ever_pinler_jobs::{Job, JobDecl, JobError, JobHandler, NewJob};
use ever_pinler_module_api::ModuleContext;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::domain::caps::{day_of, next_day};
use crate::domain::retention::{Leaving, Step, step, still_leaving};
use crate::events::AnswersLeaving;
use crate::reading::read_soon;
use crate::settings::operator_months;
use crate::store::companies::brand_row;
use crate::store::deletions::running;
use crate::store::pages::forget_uncited;
use crate::store::retention::{
    answers_through, close_days, count_removed, end_count, keep_for, oldest_answer, open_days,
    remove_some, retention_of, still_told, tell, told, uncounted_through, unread_through,
};
use crate::summarising::count_again;
use crate::tables::setup::retention;

pub(crate) const RETIRE: JobKind = JobKind::from_static("remove-old-answers");
/// A turn removes up to this many batches, each in its own transaction.
const BATCHES: usize = 20;
/// The answers one batch removes.
const BATCH: u64 = 500;
const LONGEST: Duration = Duration::from_secs(300);
/// A count that began before the days closed has ended by then.
const COUNTS_END: Duration = Duration::from_secs(300);
const COUNT_FIRST: Duration = Duration::from_secs(120);
const READ_FIRST: Duration = Duration::from_secs(3_600);
const TOMORROW: &str = "the next day";
const UNREAD: &str = "the reading of the answers that leave";
const UNCOUNTED: &str = "the counts of the days whose answers leave";
const CLOSED: &str = "the end of the counts that still run";
const MORE: &str = "the next answers to remove";

const CHOSEN: AuditType = AuditType::from_static("visibility.retention.changed");
const REMOVED: AuditType = AuditType::from_static("visibility.answers.removed");
/// How the audit record names keeping every answer.
const EVERYTHING: &str = "everything";

/// The entries of the audit record about how long answers are kept.
pub(crate) fn audited() -> [AuditDecl; 2] {
    [
        AuditDecl::new(CHOSEN, "Chose how many months a project keeps its answers"),
        AuditDecl::new(
            REMOVED,
            "Removed the answers older than the months a project keeps them",
        ),
    ]
}

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(RETIRE, RemoveOldAnswers).limit(LONGEST)
}

/// Looks after the answers of a project once a day from now on, inside the transaction that counted them.
pub(crate) async fn watch(cx: &ModuleContext, txn: &TenantTxn, project: Uuid) -> Result<(), DbErr> {
    let job = NewJob::about(RETIRE, project).key(project.to_string());
    cx.jobs().add(txn, job).await?;
    Ok(())
}

/// How many months a project keeps an answer: what an owner chose for it, else what the operator set. None: it keeps
/// everything, as it also does by a value of the operator that cannot be read.
pub(crate) fn months_kept(cx: &ModuleContext, row: Option<&retention::Model>) -> Option<u32> {
    let Some(row) = row.filter(|row| row.chosen) else {
        return operator_months(cx.env()).ok().flatten();
    };
    row.months.and_then(|months| u32::try_from(months).ok())
}

/// Keeps the answers of a project for the months an owner chose, inside the transaction of the request; none keeps
/// everything. The owner is told at once which answers leave by it.
pub(crate) async fn choose(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: Uuid,
    months: Option<i32>,
    caller: &Principal,
) -> Result<(), DbErr> {
    let before = retention_of(txn, project).await?;
    let is_chosen = before
        .as_ref()
        .is_some_and(|row| row.chosen && row.months == months);
    if is_chosen {
        return Ok(());
    }
    let words = |months: Option<u32>| {
        months.map_or_else(|| EVERYTHING.to_owned(), |months| months.to_string())
    };
    let now = cx.now();
    open_again(cx, txn, project, before.as_ref()).await?;
    keep_for(txn, cx.ids(), project, months, now).await?;
    let row = retention_of(txn, project).await?;
    let kept = months_kept(cx, row.as_ref());
    let entry = AuditEntry::by_caller(CHOSEN, caller, Door::Api)
        .about(project)
        .detail("from", words(months_kept(cx, before.as_ref())))
        .detail("to", words(kept));
    cx.audit().write(txn, entry).await?;
    if let Some(oldest) = oldest_answer(txn, project).await?
        && let Step::Tell(leaving) = step(day_of(now), oldest, kept, None)
    {
        tell_owner(cx, txn, project, leaving, now).await?;
    }
    watch(cx, txn, project).await
}

/// The daily turn of one project.
pub(crate) struct RemoveOldAnswers;

#[async_trait]
impl JobHandler<ModuleContext> for RemoveOldAnswers {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, project) = (job.scope()?, job.record()?);
        let now = cx.now();
        let txn = cx.txn(&scope).await?;
        let mut row = retention_of(&txn, project).await?;
        let Some(oldest) = oldest_answer(&txn, project).await? else {
            end_removal(cx, &txn, project, row.as_ref()).await?;
            txn.commit().await?;
            return Ok(());
        };
        if running(&txn, project).await?.is_some() {
            return Err(tomorrow(now));
        }
        let months = months_kept(cx, row.as_ref());
        let today = day_of(now);
        let before = told(row.as_ref());
        let still = before.and_then(|told| still_leaving(told, today, months));
        if still != before {
            // What a longer time keeps now is told anew before it leaves by a shorter one.
            open_again(cx, &txn, project, row.as_ref()).await?;
            tell(&txn, cx.ids(), project, still, now).await?;
            row = retention_of(&txn, project).await?;
        }
        let next = step(today, oldest, months, still);
        if !matches!(next, Step::Remove(_)) {
            end_removal(cx, &txn, project, row.as_ref()).await?;
        }
        match next {
            Step::Rest => txn.commit().await?,
            Step::Tell(leaving) => {
                tell_owner(cx, &txn, project, leaving, now).await?;
                txn.commit().await?;
            }
            Step::Remove(through) => {
                let closed = row.and_then(|row| row.removed_through);
                if closed.is_none_or(|closed| closed < through) {
                    return Err(close(cx, txn, project, through, now).await?);
                }
                txn.commit().await?;
                remove(cx, &scope, project, through).await?;
            }
        }
        Err(tomorrow(now))
    }
}

fn tomorrow(now: OffsetDateTime) -> JobError {
    JobError::not_now(TOMORROW, (next_day(now) - now).unsigned_abs())
}

async fn tell_owner(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: Uuid,
    leaving: Leaving,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    tell(txn, cx.ids(), project, Some(leaving), now).await?;
    let told = AnswersLeaving {
        project,
        through: leaving.through.to_string(),
        leaves_on: leaving.on.to_string(),
        answers: answers_through(txn, project, leaving.through).await?,
    };
    cx.events().emit(txn, &told).await?;
    Ok(())
}

/// Closes the days whose answers leave, once each answer is read and each day counted: what a day says then is what it
/// says for good. Says what the removal waits for. A project without a brand has nothing its answers are read for.
async fn close(
    cx: &ModuleContext,
    txn: TenantTxn,
    project: Uuid,
    through: Date,
    now: OffsetDateTime,
) -> Result<JobError, JobError> {
    let is_read = brand_row(&txn, project).await?.is_some();
    let wait = if is_read && unread_through(&txn, project, through).await? {
        read_soon(cx, &txn, project).await?;
        JobError::not_now(UNREAD, READ_FIRST)
    } else if uncounted_through(&txn, project, through).await? {
        count_again(cx, &txn, project, []).await?;
        JobError::not_now(UNCOUNTED, COUNT_FIRST)
    } else {
        close_days(&txn, cx.ids(), project, through, now).await?;
        JobError::not_now(CLOSED, COUNTS_END)
    };
    txn.commit().await?;
    Ok(wait)
}

/// Opens the days again that were closed for a removal which does not go on. It had closed them for the answers told to
/// leave, so while it runs both days are the same.
async fn open_again(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: Uuid,
    row: Option<&retention::Model>,
) -> Result<(), DbErr> {
    let runs = row.is_some_and(|row| {
        row.leaving_through.is_some() && row.leaving_through == row.removed_through
    });
    if runs {
        open_days(txn, project, cx.now()).await?;
    }
    Ok(())
}

/// Removes the answers up to a day, and then what was read of the pages only they cite and the notice of them. It stops
/// as soon as an owner chose another time.
async fn remove(
    cx: &ModuleContext,
    scope: &TenantScope,
    project: Uuid,
    through: Date,
) -> Result<(), JobError> {
    for _ in 0..BATCHES {
        let txn = cx.txn(scope).await?;
        if !still_told(&txn, project, through, cx.now()).await? {
            forget_uncited(&txn, Some(project)).await?;
            txn.commit().await?;
            return Ok(());
        }
        let Some(gone) = remove_some(&txn, project, through, BATCH).await? else {
            let row = retention_of(&txn, project).await?;
            end_removal(cx, &txn, project, row.as_ref()).await?;
            forget_uncited(&txn, Some(project)).await?;
            tell(&txn, cx.ids(), project, None, cx.now()).await?;
            txn.commit().await?;
            return Ok(());
        };
        count_removed(&txn, project, gone, cx.now()).await?;
        txn.commit().await?;
    }
    Err(JobError::not_now(MORE, Duration::ZERO))
}

/// Writes into the audit record what a removal took away, once it is over or its owner stopped it.
async fn end_removal(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: Uuid,
    row: Option<&retention::Model>,
) -> Result<(), DbErr> {
    let Some(row) = row.filter(|row| row.removed_answers > 0) else {
        return Ok(());
    };
    let through = row.removed_through.map(|day| day.to_string());
    let entry = AuditEntry::by_platform(REMOVED)
        .about(project)
        .detail("through", through.unwrap_or_default())
        .detail("answers", row.removed_answers);
    cx.audit().write(txn, entry).await?;
    end_count(txn, project, cx.now()).await
}
