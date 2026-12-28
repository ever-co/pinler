// SPDX-License-Identifier: Apache-2.0
//! The index checks of a connection: pages asked by people, agents and other modules, and the module's own checks,
//! each within the quota of the day and of the minute the source allows.
//!
//! One job per connection inspects the pages due, those people asked first, as many as the minute allows, and queues
//! itself for the next minute, for 18:00 UTC when only own checks wait and their share is used, or for the next day.
//! No transaction stays open while the source answers.

use ever_pinler_core::async_trait;
use ever_pinler_core::name::JobKind;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::{Job, JobDecl, JobError, JobHandler, NewJob};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_site_data_api::PageLeftIndex;
use ever_pinler_site_source_api::{Day, InspectAsk, Inspection, InspectionRefused, NO_VERDICT};
use sea_orm::prelude::Uuid;
use time::{Duration, OffsetDateTime};

use crate::domain::figures::{Compare, compared, last_settled_weeks};
use crate::domain::opportunities::{LOSING_CLICKS, losing_clicks};
use crate::domain::quota::{
    Asker, OWN_CHECK_EVERY, Used, next_day, next_minute, next_run, room_today, split,
};
use crate::import::Reader;
use crate::store::index::{self as states, Asked};
use crate::store::opportunities::{Least, reaching};
use crate::store::search::{Filter, Group, Measure, Ranges, Sort, groups};
use crate::store::search_days::newest_settled;
use crate::tables::kinds::AskedBy;
use crate::tables::setup::connection;
use crate::tables::work::index_state;

const INSPECT: JobKind = JobKind::from_static("inspect");

/// The hosts of the reports a kept link may point at.
const REPORT_HOSTS: [&str; 1] = ["search.google.com"];
/// A refused check that a later try can help is tried again after this long.
const RETRY_AFTER: Duration = Duration::minutes(15);
const NOT_SAID: &str = "The source did not say whether this page is in the index.";

/// The job of index checks.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(INSPECT, InspectPages)
}

/// The index job of a connection at a time, keyed by its minute so a run can queue the next one while it runs.
pub(crate) fn inspect_job(connection: Uuid, at: OffsetDateTime) -> NewJob {
    let minute = next_minute(at) - Duration::minutes(1);
    let mut job = NewJob::about(INSPECT, connection).key(format!("{connection}:{minute}"));
    job.run_at = Some(at);
    job
}

/// Where the asked pages stand after a call, in the order asked.
pub(crate) struct Queued {
    pub(crate) states: Vec<index_state::Model>,
    /// The pages left for the next day because today's quota is used.
    pub(crate) next_day: Vec<String>,
}

/// Queues pages a person, an agent or another module asked about: as many as today's quota still allows today, the
/// rest on the next day. A page already waiting keeps its turn.
pub(crate) async fn ask(
    cx: &ModuleContext,
    txn: &TenantTxn,
    connection: &connection::Model,
    pages: &[String],
    by: AskedBy,
    per_day: u32,
) -> Result<Queued, DbErr> {
    let now = cx.now();
    let tomorrow = next_day(now);
    let used = states::used(txn, connection.id, now.date()).await?;
    let waiting = states::waiting_for_people(txn, connection.id, tomorrow).await?;
    let waiting = u32::try_from(waiting).unwrap_or(u32::MAX);
    let room = room_today(per_day, used, Asker::People, now).saturating_sub(waiting);
    let known = states::states_of(txn, connection.id, pages).await?;
    let is_new = |page: &&String| {
        known
            .get(*page)
            .is_none_or(|state| state.next_check_at.is_none())
    };
    let fresh: Vec<String> = pages.iter().filter(is_new).cloned().collect();
    let (today, _) = split(u32::try_from(fresh.len()).unwrap_or(u32::MAX), room);
    let today = usize::try_from(today)
        .unwrap_or(usize::MAX)
        .min(fresh.len());
    let (now_pages, later) = fresh.split_at(today);
    for (part, at) in [(now_pages, now), (later, tomorrow)] {
        if part.is_empty() {
            continue;
        }
        let asked = Asked {
            connection,
            pages: part,
            by,
            at,
        };
        states::ask(txn, cx.ids(), asked, now).await?;
        cx.jobs().add(txn, inspect_job(connection.id, at)).await?;
    }
    let stored = states::states_of(txn, connection.id, pages).await?;
    let in_order = pages.iter().filter_map(|page| stored.get(page).cloned());
    Ok(Queued {
        states: in_order.collect(),
        next_day: later.to_vec(),
    })
}

/// The pages of the search rows the own checks look at: those that lost clicks, then those with the most clicks in
/// the last 28 settled days, at most `most` of the latter.
async fn search_pages(
    cx: &ModuleContext,
    txn: &TenantTxn,
    connection: &connection::Model,
    most: u64,
) -> Result<(Vec<String>, Vec<String>), DbErr> {
    let filter = Filter {
        project: connection.project_id,
        connections: vec![connection.id],
        ..Filter::default()
    };
    let yesterday = Day(cx.now().date()).previous();
    let newest = newest_settled(txn, &filter.connections).await?;
    let range = last_settled_weeks(newest.unwrap_or(yesterday));
    let ranges = Ranges {
        after: range,
        before: Some(compared(range, Compare::Previous)),
    };
    let least = Least::ClicksBefore(LOSING_CLICKS);
    let pages = reaching(txn, &filter, Group::Page, ranges, least).await?;
    let lost = |page: &crate::store::search::Grouped| {
        losing_clicks(page.before.clicks, page.after.clicks).is_some()
    };
    let losing = pages.into_iter().filter(lost).map(|page| page.key);
    let by_clicks = Sort {
        measure: Measure::Clicks,
        change: false,
        descending: true,
    };
    let current = Ranges {
        after: range,
        before: None,
    };
    let top = groups(
        txn,
        &filter,
        Group::Page,
        current,
        by_clicks,
        (most, 0),
        true,
    )
    .await?;
    let clicked = top.groups.into_iter().filter(|page| page.after.clicks > 0);
    Ok((losing.collect(), clicked.map(|page| page.key).collect()))
}

/// Plans the own checks of a connection for today, in the order of the plan: pages that left the index, pages that were
/// not in the index at the check before or got no answer, pages that lost clicks, then the pages with the most clicks,
/// none checked or queued in the last 7 days, as many as today's quota has room for.
pub(crate) async fn plan_own(
    cx: &ModuleContext,
    txn: &TenantTxn,
    connection: &connection::Model,
    per_day: u32,
) -> Result<Vec<String>, DbErr> {
    let now = cx.now();
    let used = states::used(txn, connection.id, now.date()).await?;
    let room = u64::from(per_day.saturating_sub(used.all));
    if room == 0 {
        return Ok(Vec::new());
    }
    let week_ago = now - OWN_CHECK_EVERY;
    let mut chosen = states::own_candidates(txn, connection.id, week_ago, room).await?;
    let (losing, most_clicks) = search_pages(cx, txn, connection, room).await?;
    for more in [losing, most_clicks] {
        let seen = states::recently_seen(txn, connection.id, &more, week_ago).await?;
        let fresh = more
            .into_iter()
            .filter(|page| !seen.contains(page) && !chosen.contains(page));
        let fresh: Vec<String> = fresh.collect();
        chosen.extend(fresh);
    }
    chosen.truncate(usize::try_from(room).unwrap_or(usize::MAX));
    if chosen.is_empty() {
        return Ok(chosen);
    }
    let asked = Asked {
        connection,
        pages: &chosen,
        by: AskedBy::Schedule,
        at: now,
    };
    states::ask(txn, cx.ids(), asked, now).await?;
    cx.jobs().add(txn, inspect_job(connection.id, now)).await?;
    Ok(chosen)
}

/// Queues the check of the pages of a connection that still wait for one, after the module was off.
pub(crate) async fn begin_again(
    cx: &ModuleContext,
    txn: &TenantTxn,
    connection: Uuid,
) -> Result<(), DbErr> {
    let of_people = states::next_due(txn, connection, false).await?;
    let own = states::next_due(txn, connection, true).await?;
    let Some(due) = of_people.into_iter().chain(own).min() else {
        return Ok(());
    };
    cx.jobs().withdraw(txn, &INSPECT, connection).await?;
    let job = inspect_job(connection, due.max(cx.now()));
    cx.jobs().add(txn, job).await?;
    Ok(())
}

/// An answer without a verdict does not say that a page is gone. It counts as none: the page keeps its state and is
/// asked about again.
fn with_verdict(inspection: Inspection) -> Result<Inspection, InspectionRefused> {
    if inspection.indexed || inspection.verdict != NO_VERDICT {
        return Ok(inspection);
    }
    Err(InspectionRefused {
        sentence: NOT_SAID.to_owned(),
        retry: true,
    })
}

/// The job that checks the pages due of a connection.
pub(crate) struct InspectPages;

impl InspectPages {
    /// Claims the pages this run may check, those people asked first, and counts them against today's quota.
    async fn claim(
        cx: &ModuleContext,
        reader: &Reader,
        per_day: u32,
        per_minute: u32,
    ) -> Result<Vec<index_state::Model>, JobError> {
        let (now, id) = (cx.now(), reader.connection.id);
        let txn = cx.txn(&reader.scope).await?;
        let used = states::used(&txn, id, now.date()).await?;
        let people_room = room_today(per_day, used, Asker::People, now).min(per_minute);
        let mut claimed = states::claim(&txn, id, u64::from(people_room), false, now).await?;
        let by_people = u32::try_from(claimed.len()).unwrap_or(u32::MAX);
        let after_people = Used {
            all: used.all.saturating_add(by_people),
            by_people: used.by_people.saturating_add(by_people),
        };
        let own_room = room_today(per_day, after_people, Asker::Own, now);
        let own_room = own_room.min(per_minute.saturating_sub(by_people));
        claimed.extend(states::claim(&txn, id, u64::from(own_room), true, now).await?);
        let all = u32::try_from(claimed.len()).unwrap_or(u32::MAX);
        let spent = Used { all, by_people };
        states::spend(&txn, cx.ids(), id, now.date(), spent, now).await?;
        txn.commit().await?;
        Ok(claimed)
    }

    /// Asks the source about one page and keeps the answer. False when the account was refused and the run ends.
    async fn check(
        cx: &ModuleContext,
        reader: &Reader,
        page: index_state::Model,
    ) -> Result<bool, JobError> {
        let ask = InspectAsk {
            property: reader.connection.property.clone(),
            address: page.page.clone(),
        };
        let answer = reader.source.inspect(&reader.call, ask).await;
        let now = cx.now();
        let answer = answer.map(|given| given.and_then(with_verdict));
        let inspection = match answer {
            Ok(Ok(inspection)) => inspection,
            Ok(Err(refused)) => {
                let tries_left = page.attempts.saturating_add(1) < states::MOST_ATTEMPTS;
                let again = (refused.retry && tries_left).then_some(now + RETRY_AFTER);
                let txn = cx.txn(&reader.scope).await?;
                states::refused(&txn, page, refused, again, now).await?;
                txn.commit().await?;
                return Ok(true);
            }
            Err(failed) => {
                reader.failed(cx, failed).await?;
                return Ok(false);
            }
        };
        let left = states::leaves(&page, &inspection);
        let txn = cx.txn(&reader.scope).await?;
        let kept = states::checked(&txn, page, inspection, &REPORT_HOSTS, now).await?;
        if left {
            let event = PageLeftIndex {
                state: kept.id,
                connection: kept.connection_id,
                project: kept.project_id,
                verdict: kept.verdict.clone(),
                coverage: kept.coverage.clone(),
            };
            cx.events().emit(&txn, &event).await?;
        }
        txn.commit().await?;
        Ok(true)
    }

    /// Queues the next run when pages still wait.
    async fn next(cx: &ModuleContext, reader: &Reader, per_day: u32) -> Result<(), JobError> {
        let (now, id) = (cx.now(), reader.connection.id);
        let txn = cx.txn(&reader.scope).await?;
        let used = states::used(&txn, id, now.date()).await?;
        let people = states::next_due(&txn, id, false).await?;
        let own = states::next_due(&txn, id, true).await?;
        if let Some(at) = next_run(now, per_day, used, people, own) {
            cx.jobs().add(&txn, inspect_job(id, at)).await?;
        }
        txn.commit().await?;
        Ok(())
    }
}

#[async_trait]
impl JobHandler<ModuleContext> for InspectPages {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let Some(reader) = Reader::load(cx, scope, id).await? else {
            return Ok(());
        };
        let description = &reader.description;
        let limits = (
            description.inspections_per_day,
            description.inspections_per_minute,
        );
        let (true, Some(per_day), Some(per_minute)) =
            (reader.connection.gives_index, limits.0, limits.1)
        else {
            return Ok(());
        };
        let claimed = Self::claim(cx, &reader, per_day, per_minute).await?;
        for page in claimed {
            if !Self::check(cx, &reader, page).await? {
                return Ok(());
            }
        }
        Self::next(cx, &reader, per_day).await
    }
}
