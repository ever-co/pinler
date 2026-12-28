// SPDX-License-Identifier: Apache-2.0
//! The weekly summary of a project's entries. A task of the server asks which projects of any workspace have an enabled
//! rule for it and queues one job for each that is due. The job keeps the week as a completed run of Pinler itself: one
//! finding per entry that stands elsewhere than a week ago. A week with news names the kind of alert its run raises; a
//! quiet week is kept too and raises none.

use std::collections::{HashMap, HashSet};
use std::time::Duration as Every;

use ever_pinler_alerts_api::{AlertRules, WatchedProject};
use ever_pinler_core::async_trait;
use ever_pinler_core::moment;
use ever_pinler_core::name::{JobKind, TaskName};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::{IntervalTask, Job, JobDecl, JobError, JobHandler, NewJob, TaskHandler};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_api::{NewestAsked, RecordRun, Research, RunId};
use ever_pinler_research_data_api::{Observation, Observed};
use sea_orm::{
    ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _, QuerySelect as _,
};
use serde_json::{Map, json};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::alert_kinds::SUBMISSIONS_WEEKLY;
use crate::catalogue::destinations;
use crate::tables::kinds::State;
use crate::tables::{entry, event};

const SUMMARISE: JobKind = JobKind::from_static("summarise-submissions");
/// The capability of the runs that keep a week.
pub(crate) const SUMMARY: &str = "submission-digest";
/// How long after one summary the next one is due.
const WEEK: Duration = Duration::days(7);
/// How often the server looks for projects whose summary is due.
const EVERY: Every = Every::from_hours(1);
/// What the log says when a summary fails, as before.
const NOT_RECORDED: &str =
    "The weekly submissions summary could not be recorded. It is tried again at the next interval.";
/// What is news: what a destination did, and what went out. Drafts, approvals and a person's own withdrawals are not.
const NEWS: [State; 6] = [
    State::Sent,
    State::NeedsYou,
    State::Accepted,
    State::Listed,
    State::Declined,
    State::Removed,
];

/// The task that finds the projects whose summary is due.
pub(crate) fn task() -> IntervalTask<ModuleContext> {
    let name = TaskName::from_static("weekly-summaries");
    IntervalTask::new(name, EVERY, FindDue)
}

/// The job that keeps the week of one project.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(SUMMARISE, Summarise)
}

/// A step of an entry: when it came to which state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Step {
    pub(crate) entry: Uuid,
    pub(crate) state: State,
}

/// An entry that stands elsewhere than before the week.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Change {
    pub(crate) entry: Uuid,
    pub(crate) from: Option<State>,
    pub(crate) to: State,
}

/// Each entry whose last state of the week is news and differs from its state before the week, in the order the week
/// first touched them. Both lists come oldest first.
pub(crate) fn changes(before: &[Step], week: &[Step]) -> Vec<Change> {
    let stood: HashMap<Uuid, State> = before.iter().map(|step| (step.entry, step.state)).collect();
    let stands: HashMap<Uuid, State> = week.iter().map(|step| (step.entry, step.state)).collect();
    let mut told = HashSet::new();
    let touched = week.iter().filter(|step| told.insert(step.entry));
    let changed = touched.filter_map(|step| {
        let to = stands.get(&step.entry).copied()?;
        let from = stood.get(&step.entry).copied();
        let is_news = from != Some(to) && NEWS.contains(&to);
        is_news.then_some(Change {
            entry: step.entry,
            from,
            to,
        })
    });
    changed.collect()
}

/// Whether a summary is due: none was kept yet, or the last one is a week old.
fn is_due(last: Option<OffsetDateTime>, now: OffsetDateTime) -> bool {
    last.is_none_or(|last| now - last >= WEEK)
}

/// When the last summary of the project was kept.
async fn last_kept(
    cx: &ModuleContext,
    scope: &TenantScope,
    project: ProjectId,
) -> Result<Option<Last>, JobError> {
    // A workspace that is gone takes its projects with it.
    let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
        return Ok(None);
    };
    let Ok(research) = cx.service::<dyn Research>(scope).await else {
        return Ok(None);
    };
    let asked = NewestAsked {
        project,
        capability: SUMMARY.to_owned(),
    };
    // A project that is gone has no summary either.
    let Ok(newest) = research.newest(&cx.call(&workspace), asked).await? else {
        return Ok(None);
    };
    Ok(Some(Last(newest.and_then(|run| run.completed_at))))
}

/// The moment of the last summary of a project that is there, or nothing when none was kept yet.
struct Last(Option<OffsetDateTime>);

struct FindDue;

#[async_trait]
impl TaskHandler<ModuleContext> for FindDue {
    async fn run(&self, cx: &ModuleContext) -> Result<(), JobError> {
        // Without the module of alerts nobody asks for a summary.
        let Ok(rules) = cx.provider::<dyn AlertRules>().await else {
            return Ok(());
        };
        let call = cx.installation_call();
        let watched = rules
            .projects_with_enabled(&call, SUBMISSIONS_WEEKLY)
            .await?;
        for one in watched {
            if let Err(error) = queue_when_due(cx, one).await {
                tracing::warn!(%error, "{NOT_RECORDED}");
            }
        }
        Ok(())
    }
}

/// Queues the summary of a project when it is due. Its key names the summary before it, so one week is queued once.
async fn queue_when_due(cx: &ModuleContext, one: WatchedProject) -> Result<(), JobError> {
    let scope = TenantScope::for_workspace(one.workspace);
    let Some(Last(last)) = last_kept(cx, &scope, one.project).await? else {
        return Ok(());
    };
    if !is_due(last, cx.now()) {
        return Ok(());
    }
    let id = one.project.uuid();
    let txn = cx.txn(&scope).await?;
    let after = last.map_or_else(
        || "first".to_owned(),
        |last| last.unix_timestamp().to_string(),
    );
    let job = NewJob::about(SUMMARISE, id).key(format!("{id}:{after}"));
    cx.jobs().add(&txn, job).await?;
    txn.commit().await?;
    Ok(())
}

/// The summary of one project.
pub(crate) struct Summarise;

#[async_trait]
impl JobHandler<ModuleContext> for Summarise {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, project) = (job.scope()?, ProjectId::from(job.record()?));
        let now = cx.now();
        let Some(Last(last)) = last_kept(cx, &scope, project).await? else {
            return Ok(());
        };
        if !is_due(last, now) {
            return Ok(());
        }
        let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
            return Ok(());
        };
        let Ok(research) = cx.service::<dyn Research>(&scope).await else {
            return Ok(());
        };
        let since = last.unwrap_or(now - WEEK);
        let txn = cx.txn(&scope).await?;
        let found = observed(cx, &txn, project, since, now).await?;
        let record = summary(project, RunId(cx.ids().next()), since, now, found);
        // A project that is gone by now needs no summary.
        if research
            .record(&cx.call(&workspace), &txn, record)
            .await?
            .is_ok()
        {
            txn.commit().await?;
        }
        Ok(())
    }
}

/// The steps of the project's entries, oldest first.
async fn steps(
    txn: &TenantTxn,
    project: ProjectId,
    which: sea_orm::Condition,
) -> Result<Vec<Step>, DbErr> {
    let rows: Vec<(Uuid, State)> = event::Entity::find()
        .select_only()
        .column(event::Column::SubmissionId)
        .column(event::Column::State)
        .filter(event::Column::ProjectId.eq(project.uuid()))
        .filter(which)
        .order_by_asc(event::Column::CreatedAt)
        .order_by_asc(event::Column::Id)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let steps = rows.into_iter().map(|(entry, state)| Step { entry, state });
    Ok(steps.collect())
}

/// One finding per entry the week moved, named by its destination.
async fn observed(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: ProjectId,
    since: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<Vec<Observation>, DbErr> {
    let at = event::Column::CreatedAt;
    let in_week = sea_orm::Condition::all().add(at.gt(since)).add(at.lte(now));
    let week = steps(txn, project, in_week).await?;
    let touched: HashSet<Uuid> = week.iter().map(|step| step.entry).collect();
    if touched.is_empty() {
        return Ok(Vec::new());
    }
    let of_these = event::Column::SubmissionId.is_in(touched.iter().copied());
    let earlier = sea_orm::Condition::all().add(at.lte(since)).add(of_these);
    let before = steps(txn, project, earlier).await?;
    let changes = changes(&before, &week);
    let moved = entry::Column::Id.is_in(changes.iter().map(|change| change.entry));
    let rows: Vec<(Uuid, String, Option<String>)> = entry::Entity::find()
        .select_only()
        .column(entry::Column::Id)
        .column(entry::Column::DestinationId)
        .column(entry::Column::ReceiptUrl)
        .filter(moved)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let mut entries: HashMap<Uuid, (String, Option<String>)> = rows
        .into_iter()
        .map(|(id, destination, url)| (id, (destination, url)))
        .collect();
    let catalogue = destinations(cx).ok();
    let name = |destination: &str| {
        let playbook = catalogue
            .as_ref()
            .and_then(|catalogue| catalogue.get(destination));
        playbook.map_or_else(|| destination.to_owned(), |playbook| playbook.name.clone())
    };
    let observations = changes.iter().filter_map(|change| {
        let (destination, url) = entries.remove(&change.entry)?;
        let mut details = Map::new();
        details.insert("submissionId".to_owned(), json!(change.entry));
        details.insert("destinationId".to_owned(), json!(destination));
        details.insert("from".to_owned(), json!(change.from.map(State::word)));
        Some(Observation {
            kind: "submission".to_owned(),
            label: name(&destination),
            value: Some(Observed::Text(change.to.word())),
            url,
            details: Some(details),
        })
    });
    Ok(observations.collect())
}

/// The run that keeps the week. Only a week with news names the kind of alert.
fn summary(
    project: ProjectId,
    run: RunId,
    since: OffsetDateTime,
    now: OffsetDateTime,
    observations: Vec<Observation>,
) -> RecordRun {
    let time = |at: OffsetDateTime| json!(moment::text(at).unwrap_or_default());
    let mut input = Map::new();
    input.insert("since".to_owned(), time(since));
    input.insert("until".to_owned(), time(now));
    let trigger = (!observations.is_empty()).then(|| SUBMISSIONS_WEEKLY.to_string());
    RecordRun {
        id: run,
        project,
        capability: SUMMARY.to_owned(),
        series_key: format!("digest:{}", project.uuid()),
        input,
        observations,
        recommendations: Vec::new(),
        at: now,
        trigger,
    }
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;

    fn step(entry: u128, state: State) -> Step {
        Step {
            entry: Uuid::from_u128(entry),
            state,
        }
    }

    #[test]
    fn a_week_lists_each_entry_whose_state_changed_in_it_once_with_its_state_before() {
        let (listed, new, back) = (1, 2, 3);
        let before = [
            step(listed, State::Draft),
            step(listed, State::Sent),
            step(back, State::Listed),
        ];
        let week = [
            step(new, State::Draft),
            step(new, State::Approved),
            step(listed, State::Listed),
            step(new, State::Sent),
            step(back, State::Removed),
            step(back, State::Listed),
        ];
        let told = |entry: u128, from, to| Change {
            entry: Uuid::from_u128(entry),
            from,
            to,
        };
        let expected = [
            told(new, None, State::Sent),
            told(listed, Some(State::Sent), State::Listed),
        ];
        assert_eq!(changes(&before, &week), expected);
    }

    #[test]
    fn drafts_approvals_and_withdrawals_are_not_news() {
        let (draft, approved, withdrawn) = (1, 2, 3);
        let before = [
            step(approved, State::Draft),
            step(withdrawn, State::NeedsYou),
        ];
        let week = [
            step(draft, State::Draft),
            step(approved, State::Approved),
            step(withdrawn, State::Withdrawn),
        ];
        assert_eq!(changes(&before, &week), []);
    }

    #[test]
    fn a_summary_is_due_at_once_and_then_every_seven_days() {
        let now = datetime!(2026-12-22 09:00 UTC);
        assert!(is_due(None, now));
        assert!(!is_due(Some(now - Duration::days(6)), now));
        assert!(is_due(Some(now - Duration::days(7)), now));
    }
}
