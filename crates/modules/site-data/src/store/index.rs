// SPDX-License-Identifier: Apache-2.0
//! The index states of pages and the quota of inspections of a connection.
//!
//! A page waits for its check while `next_check_at` is set; its state stays the answer of the check before, so a page
//! that leaves the index can be told apart. A check claims its pages by moving `next_check_at` a few minutes on before
//! the source is asked, so the next run does not ask the same pages. Runs of one connection are keyed by their minute
//! and seldom meet; when two do, a page is asked twice at most, which costs quota and nothing else.

use std::collections::BTreeMap;

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_site_source_api::{Inspection, InspectionRefused};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, ExprTrait};
use sea_orm::{IntoActiveModel, QueryOrder, QuerySelect};
use time::{Date, Duration, OffsetDateTime};

use super::{change, workspace};
use crate::domain::quota::Used;
use crate::tables::kinds::{AskedBy, IndexState, QuotaKind};
use crate::tables::setup::connection;
use crate::tables::work::{index_state, quota_day};

/// A claimed page is asked again after this long when its check never ended.
const CLAIM: Duration = Duration::minutes(10);
/// A page is asked about this many times in a row before the check gives up.
pub(crate) const MOST_ATTEMPTS: i32 = 5;
/// The sentence kept on a page that was in the index at the check before and is not now.
pub(crate) const LEFT_INDEX: &str = "The page was in the index at the check before and is not now.";

/// The stored states of some pages of a connection, by address.
pub(crate) async fn states_of(
    txn: &TenantTxn,
    connection: Uuid,
    pages: &[String],
) -> Result<BTreeMap<String, index_state::Model>, DbErr> {
    let found = index_state::Entity::find()
        .filter(index_state::Column::WorkspaceId.eq(workspace(txn)))
        .filter(index_state::Column::ConnectionId.eq(connection))
        .filter(index_state::Column::Page.is_in(pages.iter().cloned()))
        .all(txn.conn())
        .await?;
    Ok(found
        .into_iter()
        .map(|state| (state.page.clone(), state))
        .collect())
}

/// A page of the list of index states.
pub(crate) struct StatesPage {
    pub(crate) states: Vec<index_state::Model>,
    pub(crate) total: u64,
}

/// The index states of a project's connections, the pages waiting first, then the newest checks, then by address.
pub(crate) async fn list(
    txn: &TenantTxn,
    connections: &[Uuid],
    state: Option<IndexState>,
    limit: u64,
    offset: u64,
) -> Result<StatesPage, DbErr> {
    let mut query = index_state::Entity::find()
        .filter(index_state::Column::WorkspaceId.eq(workspace(txn)))
        .filter(index_state::Column::ConnectionId.is_in(connections.iter().copied()));
    if let Some(state) = state {
        query = query.filter(index_state::Column::State.eq(state));
    }
    let total = query.clone().count(txn.conn()).await?;
    let waiting = Expr::col(index_state::Column::NextCheckAt).is_null();
    let states = query
        .order_by_asc(waiting)
        .order_by_desc(index_state::Column::CheckedAt)
        .order_by_asc(index_state::Column::Page)
        .limit(limit)
        .offset(offset)
        .all(txn.conn())
        .await?;
    Ok(StatesPage { states, total })
}

/// Pages asked to be checked, with who asked and when the check may run.
pub(crate) struct Asked<'a> {
    pub(crate) connection: &'a connection::Model,
    pub(crate) pages: &'a [String],
    pub(crate) by: AskedBy,
    pub(crate) at: OffsetDateTime,
}

/// Queues the pages for a check at `asked.at`: a new page waits, a page with a state keeps it until its check. A page
/// already queued earlier keeps its turn.
pub(crate) async fn ask(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    asked: Asked<'_>,
    now: OffsetDateTime,
) -> Result<Vec<index_state::Model>, DbErr> {
    let known = states_of(txn, asked.connection.id, asked.pages).await?;
    let mut queued = Vec::with_capacity(asked.pages.len());
    for page in asked.pages {
        let state = match known.get(page) {
            Some(state) if state.next_check_at.is_some_and(|at| at <= asked.at) => state.clone(),
            Some(state) => {
                let mut changed = state.clone().into_active_model();
                changed.next_check_at = Set(Some(asked.at));
                changed.asked_by = Set(asked.by);
                changed.attempts = Set(0);
                changed.updated_at = Set(now);
                change(txn, changed, index_state::Column::WorkspaceId).await?
            }
            None => {
                let new = index_state::ActiveModel {
                    id: Set(ids.next()),
                    project_id: Set(asked.connection.project_id),
                    connection_id: Set(asked.connection.id),
                    page: Set(page.clone()),
                    state: Set(IndexState::Waiting),
                    verdict: Set(None),
                    coverage: Set(None),
                    last_crawl_at: Set(None),
                    report_link: Set(None),
                    checked_at: Set(None),
                    next_check_at: Set(Some(asked.at)),
                    asked_by: Set(asked.by),
                    reason: Set(None),
                    attempts: Set(0),
                    workspace_id: Set(workspace(txn)),
                    created_at: Set(now),
                    updated_at: Set(now),
                };
                new.insert(txn.conn()).await?
            }
        };
        queued.push(state);
    }
    Ok(queued)
}

/// The pages people asked for that wait for a check before `before`, of a connection.
pub(crate) async fn waiting_for_people(
    txn: &TenantTxn,
    connection: Uuid,
    before: OffsetDateTime,
) -> Result<u64, DbErr> {
    index_state::Entity::find()
        .filter(index_state::Column::WorkspaceId.eq(workspace(txn)))
        .filter(index_state::Column::ConnectionId.eq(connection))
        .filter(index_state::Column::NextCheckAt.lt(before))
        .filter(index_state::Column::AskedBy.ne(AskedBy::Schedule))
        .count(txn.conn())
        .await
}

/// The use of a connection's quota on a day.
pub(crate) async fn used(txn: &TenantTxn, connection: Uuid, day: Date) -> Result<Used, DbErr> {
    let found = quota_row(txn, connection, day).await?;
    let used = found.map_or_else(Used::default, |row| Used {
        all: u32::try_from(row.used).unwrap_or_default(),
        by_people: u32::try_from(row.used_by_people).unwrap_or_default(),
    });
    Ok(used)
}

async fn quota_row(
    txn: &TenantTxn,
    connection: Uuid,
    day: Date,
) -> Result<Option<quota_day::Model>, DbErr> {
    quota_day::Entity::find()
        .filter(quota_day::Column::WorkspaceId.eq(workspace(txn)))
        .filter(quota_day::Column::ConnectionId.eq(connection))
        .filter(quota_day::Column::Day.eq(day))
        .filter(quota_day::Column::Kind.eq(QuotaKind::Inspect))
        .one(txn.conn())
        .await
}

/// Counts inspections against the quota of a day.
pub(crate) async fn spend(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    connection: Uuid,
    day: Date,
    spent: Used,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let all = i32::try_from(spent.all).unwrap_or(i32::MAX);
    let by_people = i32::try_from(spent.by_people).unwrap_or(i32::MAX);
    if let Some(row) = quota_row(txn, connection, day).await? {
        let (used, used_by_people) = (row.used, row.used_by_people);
        let mut changed = row.into_active_model();
        changed.used = Set(used.saturating_add(all));
        changed.used_by_people = Set(used_by_people.saturating_add(by_people));
        changed.updated_at = Set(now);
        change(txn, changed, quota_day::Column::WorkspaceId).await?;
        return Ok(());
    }
    let new = quota_day::ActiveModel {
        id: Set(ids.next()),
        connection_id: Set(connection),
        day: Set(day),
        kind: Set(QuotaKind::Inspect),
        used: Set(all),
        used_by_people: Set(by_people),
        workspace_id: Set(workspace(txn)),
        created_at: Set(now),
        updated_at: Set(now),
    };
    new.insert(txn.conn()).await.map(drop)
}

/// Claims up to `most` pages due for a check at `now`, the own checks when `own` is true, else those people asked; the
/// oldest turn first, then by address.
pub(crate) async fn claim(
    txn: &TenantTxn,
    connection: Uuid,
    most: u64,
    own: bool,
    now: OffsetDateTime,
) -> Result<Vec<index_state::Model>, DbErr> {
    if most == 0 {
        return Ok(Vec::new());
    }
    let due = of_asker(txn, connection, own)
        .filter(index_state::Column::NextCheckAt.lte(now))
        .order_by_asc(index_state::Column::NextCheckAt)
        .order_by_asc(index_state::Column::Page)
        .limit(most)
        .all(txn.conn())
        .await?;
    let mut claimed = Vec::with_capacity(due.len());
    for state in due {
        let mut changed = state.into_active_model();
        changed.next_check_at = Set(Some(now + CLAIM));
        claimed.push(change(txn, changed, index_state::Column::WorkspaceId).await?);
    }
    Ok(claimed)
}

/// The pages of a connection asked by the schedule when `own` is true, else by anyone else.
fn of_asker(txn: &TenantTxn, connection: Uuid, own: bool) -> sea_orm::Select<index_state::Entity> {
    let found = index_state::Entity::find()
        .filter(index_state::Column::WorkspaceId.eq(workspace(txn)))
        .filter(index_state::Column::ConnectionId.eq(connection));
    if own {
        found.filter(index_state::Column::AskedBy.eq(AskedBy::Schedule))
    } else {
        found.filter(index_state::Column::AskedBy.ne(AskedBy::Schedule))
    }
}

/// When the soonest page waits for a check, of the own checks when `own` is true, else of those people asked.
pub(crate) async fn next_due(
    txn: &TenantTxn,
    connection: Uuid,
    own: bool,
) -> Result<Option<OffsetDateTime>, DbErr> {
    let soonest: Option<Option<OffsetDateTime>> = of_asker(txn, connection, own)
        .select_only()
        .column_as(Expr::col(index_state::Column::NextCheckAt).min(), "soonest")
        .into_tuple()
        .one(txn.conn())
        .await?;
    Ok(soonest.flatten())
}

/// Whether a stored page left the index with this answer.
#[must_use]
pub(crate) fn leaves(before: &index_state::Model, inspection: &Inspection) -> bool {
    before.state == IndexState::Indexed && !inspection.indexed
}

/// Keeps the answer of a check; a report link is kept only when it points at the source's own report.
pub(crate) async fn checked(
    txn: &TenantTxn,
    before: index_state::Model,
    inspection: Inspection,
    report_hosts: &[&str],
    now: OffsetDateTime,
) -> Result<index_state::Model, DbErr> {
    let left = leaves(&before, &inspection);
    let link = inspection.report_link.filter(|link| {
        report_hosts
            .iter()
            .any(|host| link.starts_with(&format!("https://{host}/")))
    });
    let mut changed = before.into_active_model();
    let state = if inspection.indexed {
        IndexState::Indexed
    } else {
        IndexState::NotIndexed
    };
    changed.state = Set(state);
    changed.verdict = Set(Some(inspection.verdict));
    changed.coverage = Set(inspection.coverage);
    changed.last_crawl_at = Set(inspection.last_crawl_at);
    changed.report_link = Set(link);
    changed.checked_at = Set(Some(now));
    changed.next_check_at = Set(None);
    changed.reason = Set(left.then(|| LEFT_INDEX.to_owned()));
    changed.attempts = Set(0);
    changed.updated_at = Set(now);
    change(txn, changed, index_state::Column::WorkspaceId).await
}

/// Keeps a refusal: one that a later try can help waits for `again`, the others fail with their sentence. A page whose
/// tries all brought nothing keeps what was known of it, so a later check still sees that it left the index.
pub(crate) async fn refused(
    txn: &TenantTxn,
    before: index_state::Model,
    refused: InspectionRefused,
    again: Option<OffsetDateTime>,
    now: OffsetDateTime,
) -> Result<index_state::Model, DbErr> {
    let attempts = before.attempts.saturating_add(1);
    let is_known = matches!(before.state, IndexState::Indexed | IndexState::NotIndexed);
    let is_kept = refused.retry && is_known;
    let mut changed = before.into_active_model();
    if again.is_none() {
        changed.checked_at = Set(Some(now));
    }
    if again.is_none() && !is_kept {
        changed.state = Set(IndexState::Failed);
    }
    changed.next_check_at = Set(again);
    changed.reason = Set(Some(refused.sentence));
    changed.attempts = Set(attempts);
    changed.updated_at = Set(now);
    change(txn, changed, index_state::Column::WorkspaceId).await
}

/// The pages of a connection in the order of the own checks, none checked or queued since `checked_before`: pages
/// that left the index, then pages not in the index at the check before and pages whose last tries brought nothing.
pub(crate) async fn own_candidates(
    txn: &TenantTxn,
    connection: Uuid,
    checked_before: OffsetDateTime,
    most: u64,
) -> Result<Vec<String>, DbErr> {
    let left = Expr::col(index_state::Column::Reason)
        .eq(LEFT_INDEX)
        .if_null(false);
    let is_open = index_state::Column::State
        .eq(IndexState::NotIndexed)
        .or(index_state::Column::Attempts.gte(MOST_ATTEMPTS));
    let pages: Vec<String> = index_state::Entity::find()
        .filter(index_state::Column::WorkspaceId.eq(workspace(txn)))
        .filter(index_state::Column::ConnectionId.eq(connection))
        .filter(is_open)
        .filter(index_state::Column::NextCheckAt.is_null())
        .filter(index_state::Column::CheckedAt.lt(checked_before))
        .select_only()
        .column(index_state::Column::Page)
        .order_by_desc(left)
        .order_by_asc(index_state::Column::CheckedAt)
        .order_by_asc(index_state::Column::Page)
        .limit(most)
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(pages)
}

/// Of some pages, those checked or queued since `checked_before`, which the own checks leave alone.
pub(crate) async fn recently_seen(
    txn: &TenantTxn,
    connection: Uuid,
    pages: &[String],
    checked_before: OffsetDateTime,
) -> Result<Vec<String>, DbErr> {
    let states = states_of(txn, connection, pages).await?;
    let recent = states.into_values().filter(|state| {
        let queued = state.next_check_at.is_some();
        let fresh = state.checked_at.is_some_and(|at| at >= checked_before);
        queued || fresh
    });
    Ok(recent.map(|state| state.page).collect())
}
