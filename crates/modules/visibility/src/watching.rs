// SPDX-License-Identifier: Apache-2.0
//! Once a day, a look at the figures of a project for what its owner should hear of: the prompts asked in both weeks
//! named the brand less in the last seven days than in the seven before, by more than chance explains, or prompts began
//! to lead to competitors only. Each is told once, and again only after it was over; a fall is over after three days
//! without it. The job ends when two weeks went without an answer; the next count of a day starts it again. While a
//! project is paused with answers nobody read, it looks once a day whether the pause is over.

use std::collections::BTreeSet;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::JobKind;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::{Job, JobDecl, JobError, JobHandler, NewJob};
use ever_pinler_module_api::ModuleContext;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::domain::caps::{day_of, next_day};
use crate::domain::figures::{Figure, Period, visibility};
use crate::domain::watch::{asked_in_both, dropped, news, standing};
use crate::events::{ContentGapsFound, VisibilityDropped};
use crate::http::{before, open_gaps};
use crate::store::companies::{brand_row, companies_of};
use crate::store::figures::{Days, Filter, period};
use crate::store::notices::{forget, last_held, remember, still_hold, told};
use crate::store::pauses::paused_since;
use crate::store::retention::{uncounted_through, unread_between};
use crate::tables::kinds::{CompanyKind, NoticeKind};
use crate::weekly::tell_of_the_week;

pub(crate) const WATCH: JobKind = JobKind::from_static("watch-figures");
const LONGEST: Duration = Duration::from_secs(120);
/// How long yesterday's counts may still take.
const COUNT_FIRST: Duration = Duration::from_secs(120);
/// The days of a week compared with the week before, and of the period gaps are looked for in.
const WEEK: i64 = 7;
const MONTH: i64 = 30;
/// The prompts an event names; it always says how many there are.
const NAMED: usize = 20;
const TOMORROW: &str = "the next day";
const UNCOUNTED: &str = "the counts of the day before";
const UNREAD: &str = "the reading of the answers of these days";

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(WATCH, WatchFigures).limit(LONGEST)
}

/// Looks at the figures of a project once a day from now on, inside the transaction that counted them.
pub(crate) async fn watch_figures(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: Uuid,
) -> Result<(), DbErr> {
    let job = NewJob::about(WATCH, project).key(project.to_string());
    cx.jobs().add(txn, job).await?;
    Ok(())
}

/// The daily turn of one project.
pub(crate) struct WatchFigures;

#[async_trait]
impl JobHandler<ModuleContext> for WatchFigures {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, project) = (job.scope()?, job.record()?);
        let now = cx.now();
        let last = day_of(now).previous_day().unwrap_or(Date::MIN);
        let txn = cx.txn(&scope).await?;
        if uncounted_through(&txn, project, last).await? {
            return Err(JobError::not_now(UNCOUNTED, COUNT_FIRST));
        }
        // After a change of names an answer is counted as it was read before. Without a brand nothing is read at all.
        let is_read = brand_row(&txn, project).await?.is_some();
        if is_read && unread_between(&txn, project, up_to(last, MONTH)).await? {
            let is_paused = paused_since(&txn, project).await?.is_some();
            let wait = if is_paused {
                rest_of_day(now)
            } else {
                COUNT_FIRST
            };
            return Err(JobError::not_now(UNREAD, wait));
        }
        let week = up_to(last, WEEK);
        let all = Filter::default();
        let recent = period(&txn, project, &all, week).await?;
        let earlier = period(&txn, project, &all, before(week)).await?;
        if recent.is_empty() && earlier.is_empty() {
            return Ok(());
        }
        tell_of_a_drop(cx, &txn, project, last, (&earlier, &recent)).await?;
        tell_of_gaps(cx, &txn, project, last).await?;
        txn.commit().await?;
        // The week reads whole answers. Should that fail, what was told above stays told.
        let txn = cx.txn(&scope).await?;
        tell_of_the_week(cx, &txn, project, last).await?;
        txn.commit().await?;
        Err(JobError::not_now(TOMORROW, rest_of_day(now)))
    }
}

fn rest_of_day(now: OffsetDateTime) -> Duration {
    (next_day(now) - now).unsigned_abs()
}

fn up_to(last: Date, days: i64) -> Days {
    Days {
        from: last.saturating_sub(time::Duration::days(days - 1)),
        to: last,
    }
}

/// Tells of a fall on what was asked in both weeks: a prompt added since moves the figure too, and nobody named the
/// brand less for it.
async fn tell_of_a_drop(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: Uuid,
    last: Date,
    (earlier, recent): (&Period, &Period),
) -> Result<(), JobError> {
    let brand = companies_of(txn, project, CompanyKind::Brand).await?;
    let Some(brand) = brand.first().map(|brand| brand.company.id) else {
        return Ok(());
    };
    let [then, now] = asked_in_both(earlier, recent, brand).map(|week| visibility(&week, brand));
    let holds: BTreeSet<Uuid> = dropped(then, now).then_some(brand).into_iter().collect();
    let kind = NoticeKind::Drop;
    let known = last_held(txn, project, kind).await?;
    let found = standing(&known, &holds, day_of(cx.now()));
    forget(txn, project, kind, &found.over).await?;
    still_hold(txn, project, kind, &found.holds, cx.now()).await?;
    if found.began.is_empty() {
        return Ok(());
    }
    remember(txn, cx.ids(), project, kind, &found.began, cx.now()).await?;
    let share = |figure: Option<Figure>| figure.map_or(0.0, |figure| figure.value);
    let event = VisibilityDropped {
        project,
        through: last.to_string(),
        before: share(then),
        now: share(now),
        answers: now.map_or(0, |figure| figure.answers),
    };
    cx.events().emit(txn, &event).await?;
    Ok(())
}

async fn tell_of_gaps(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: Uuid,
    last: Date,
) -> Result<(), JobError> {
    let open = open_gaps(txn, project, &Filter::default(), up_to(last, MONTH)).await?;
    let kind = NoticeKind::Gap;
    let found = news(&told(txn, project, kind).await?, &open);
    forget(txn, project, kind, &found.ended).await?;
    if found.began.is_empty() {
        return Ok(());
    }
    remember(txn, cx.ids(), project, kind, &found.began, cx.now()).await?;
    let event = ContentGapsFound {
        project,
        count: found.began.len(),
        prompts: found.began.into_iter().take(NAMED).collect(),
    };
    cx.events().emit(txn, &event).await?;
    Ok(())
}
