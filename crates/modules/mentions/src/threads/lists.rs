// SPDX-License-Identifier: Apache-2.0
//! The threads of a project as lists: those with a follow-up due first, how many are where, and the lines of the
//! report.

use std::collections::HashMap;

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::ProjectId;
use sea_orm::sea_query::{CaseStatement, Expr};
use sea_orm::{
    ColumnTrait as _, Condition, EntityTrait as _, PaginatorTrait as _, QueryFilter as _,
    QueryOrder as _, QuerySelect as _,
};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{timing, view};
use crate::domain::threads::kinds::{PitchPurpose, ThreadState};
use crate::domain::threads::timing::{FollowUpSettings, follow_up_cutoff};
use crate::domain::threads::view::{ReportLine, ThreadView};
use crate::pitches::labels;
use crate::tables::{pitch, thread};

/// Which threads of a project.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Which {
    pub(crate) state: Option<ThreadState>,
    pub(crate) prospect: Option<Uuid>,
}

/// How many threads are in each state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Counts(HashMap<ThreadState, u64>);

impl Counts {
    pub(crate) fn of(&self, state: ThreadState) -> u64 {
        self.0.get(&state).copied().unwrap_or_default()
    }

    /// How many threads a list shows, with a state asked for or without.
    pub(crate) fn shown(&self, state: Option<ThreadState>) -> u64 {
        state.map_or_else(|| self.0.values().sum(), |state| self.of(state))
    }
}

/// What a list needs of the pitch that opened a thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Opening {
    pub(crate) id: Uuid,
    pub(crate) subject: String,
    pub(crate) target_url: String,
    pub(crate) sent_at: Option<OffsetDateTime>,
}

impl From<&pitch::Model> for Opening {
    fn from(row: &pitch::Model) -> Self {
        Self {
            id: row.id,
            subject: row.subject.clone(),
            target_url: row.target_url.clone(),
            sent_at: row.sent_at,
        }
    }
}

fn of(txn: &TenantTxn, project: ProjectId, prospect: Option<Uuid>) -> Condition {
    Condition::all()
        .add(thread::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .add(thread::Column::ProjectId.eq(project.uuid()))
        .add_option(prospect.map(|id| thread::Column::ProspectId.eq(id)))
}

/// A follow-up is due: we wrote last, fewer than the limit went out, and the delay passed.
fn is_due(settings: FollowUpSettings, now: OffsetDateTime) -> Condition {
    Condition::all()
        .add(thread::Column::State.eq(ThreadState::Sent))
        .add(thread::Column::FollowUpsSent.lt(settings.limit))
        .add(thread::Column::LastOutgoingAt.lte(follow_up_cutoff(settings, now)))
}

/// The pitches that opened these threads, by thread.
async fn openings(
    txn: &TenantTxn,
    threads: impl IntoIterator<Item = Uuid>,
) -> Result<HashMap<Uuid, Opening>, DbErr> {
    type Found = (Uuid, Uuid, String, String, Option<OffsetDateTime>);
    let found: Vec<Found> = pitch::Entity::find()
        .select_only()
        .column(pitch::Column::ThreadId)
        .column(pitch::Column::Id)
        .column(pitch::Column::Subject)
        .column(pitch::Column::TargetUrl)
        .column(pitch::Column::SentAt)
        .filter(pitch::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(pitch::Column::ThreadId.is_in(threads))
        .filter(pitch::Column::Purpose.eq(PitchPurpose::Pitch))
        .into_tuple()
        .all(txn.conn())
        .await?;
    let openings = found
        .into_iter()
        .map(|(thread, id, subject, target_url, sent_at)| {
            let opening = Opening {
                id,
                subject,
                target_url,
                sent_at,
            };
            (thread, opening)
        });
    Ok(openings.collect())
}

/// One page of the threads: those with a follow-up due first, then the latest changed.
pub(crate) async fn list(
    txn: &TenantTxn,
    project: ProjectId,
    which: Which,
    settings: FollowUpSettings,
    now: OffsetDateTime,
    page: (u64, u64),
) -> Result<Vec<ThreadView>, DbErr> {
    let state = which.state.map(|state| thread::Column::State.eq(state));
    let due_first: Expr = CaseStatement::new()
        .case(is_due(settings, now), 0)
        .finally(1)
        .into();
    let (limit, offset) = page;
    let rows = thread::Entity::find()
        .filter(of(txn, project, which.prospect).add_option(state))
        .order_by_asc(due_first)
        .order_by_desc(thread::Column::UpdatedAt)
        .order_by_asc(thread::Column::Id)
        .limit(limit)
        .offset(offset)
        .all(txn.conn())
        .await?;
    let pages = labels(txn, rows.iter().map(|row| row.prospect_id)).await?;
    let openings = openings(txn, rows.iter().map(|row| row.id)).await?;
    let shown = rows.into_iter().filter_map(|row| {
        let page = pages.get(&row.prospect_id)?.clone();
        let opening = openings.get(&row.id)?;
        Some(view(row, page, opening, settings, now))
    });
    Ok(shown.collect())
}

/// How many threads are in each state, of the project or of one prospect.
pub(crate) async fn counts(
    txn: &TenantTxn,
    project: ProjectId,
    prospect: Option<Uuid>,
) -> Result<Counts, DbErr> {
    let states: Vec<(ThreadState, i64)> = thread::Entity::find()
        .select_only()
        .column(thread::Column::State)
        .column_as(thread::Column::Id.count(), "threads")
        .filter(of(txn, project, prospect))
        .group_by(thread::Column::State)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let counted = states
        .into_iter()
        .map(|(state, count)| (state, u64::try_from(count).unwrap_or_default()));
    Ok(Counts(counted.collect()))
}

/// How many threads are due a follow-up, of the project or of one prospect.
pub(crate) async fn due(
    txn: &TenantTxn,
    project: ProjectId,
    prospect: Option<Uuid>,
    settings: FollowUpSettings,
    now: OffsetDateTime,
) -> Result<u64, DbErr> {
    thread::Entity::find()
        .filter(of(txn, project, prospect).add(is_due(settings, now)))
        .count(txn.conn())
        .await
}

/// One page of the report, the oldest thread first.
pub(crate) async fn report(
    txn: &TenantTxn,
    project: ProjectId,
    limit: u64,
    offset: u64,
) -> Result<Vec<ReportLine>, DbErr> {
    let rows = thread::Entity::find()
        .filter(of(txn, project, None))
        .order_by_asc(thread::Column::CreatedAt)
        .order_by_asc(thread::Column::Id)
        .limit(limit)
        .offset(offset)
        .all(txn.conn())
        .await?;
    let pages = labels(txn, rows.iter().map(|row| row.prospect_id)).await?;
    let openings = openings(txn, rows.iter().map(|row| row.id)).await?;
    let lines = rows.into_iter().filter_map(|row| {
        let page = pages.get(&row.prospect_id)?.clone();
        let follow_ups_sent = timing(&row).follow_ups_sent;
        Some(ReportLine {
            thread_id: row.id,
            prospect_id: row.prospect_id,
            page: page.address,
            host: page.host,
            title: page.title,
            recipient: row.recipient,
            state: row.state,
            sent_at: openings.get(&row.id)?.sent_at,
            follow_ups_sent,
            last_reply_at: row.last_incoming_at,
            placement_url: row.placement_url,
            placement_checked_at: row.placement_checked_at,
            placement_problem: row.placement_problem,
            updated_at: row.updated_at,
        })
    });
    Ok(lines.collect())
}
