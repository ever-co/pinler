// SPDX-License-Identifier: Apache-2.0
//! The stored prospects of a project. A step that changes one takes its row by writing it and works from what it holds
//! then, so a reading or a reason somebody else added meanwhile is kept.

use std::collections::HashMap;

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_page_text::ContactPoint;
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::sea_query::extension::postgres::PgExpr as _;
use sea_orm::sea_query::{Expr, OnConflict};
use sea_orm::{
    ColumnTrait as _, Condition, EntityTrait as _, PaginatorTrait as _, QueryFilter as _,
    QueryOrder as _, QuerySelect as _,
};
use serde_json::Value;
use uuid::Uuid;

use crate::domain::prospects::{Candidate, Known};
use crate::domain::reasons::{Reading, Reason, ReasonKind, reading_reasons};
use crate::pitches;
use crate::tables::kinds::{PageState, ProspectState};
use crate::tables::prospect::{self, Contacts, LatestReading, Reasons};

/// How many addresses one statement looks for or adds.
const BATCH: usize = 200;

/// Which prospects of a project.
#[derive(Debug, Clone, Default)]
pub(crate) struct Which {
    pub(crate) state: Option<ProspectState>,
    pub(crate) reason: Option<ReasonKind>,
    pub(crate) host: Option<String>,
}

/// How many prospects are in each state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Counts {
    pub(crate) open: u64,
    pub(crate) shortlisted: u64,
    pub(crate) skipped: u64,
}

/// What a search or an import brought.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Stored {
    pub(crate) added: u64,
    pub(crate) updated: u64,
}

pub(crate) fn address_key(address: &str) -> String {
    ever_pinler_stable_json::sha256(&Value::from(address))
}

fn of(txn: &TenantTxn, project: ProjectId) -> Condition {
    Condition::all()
        .add(prospect::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .add(prospect::Column::ProjectId.eq(project.uuid()))
}

/// Writes the changed columns of one prospect.
async fn write(txn: &TenantTxn, change: prospect::ActiveModel) -> Result<prospect::Model, DbErr> {
    prospect::Entity::update(change)
        .validate()?
        .filter(prospect::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .exec(txn.conn())
        .await
}

/// The columns that hold the reasons of a prospect.
fn with_reasons(row: &mut prospect::ActiveModel, reasons: Vec<Reason>) {
    let kinds = reasons.iter().map(|reason| reason.kind.as_str().to_owned());
    row.reason_kinds = Set(kinds.collect());
    row.reason_count = Set(i32::try_from(reasons.len()).unwrap_or(i32::MAX));
    row.reasons = Set(Reasons(reasons));
}

fn known(row: &prospect::Model) -> Known {
    Known {
        reasons: row.reasons.0.clone(),
        reading: row.reading.clone().map(|reading| reading.0),
        title: row.title.clone(),
    }
}

pub(crate) async fn find(
    txn: &TenantTxn,
    project: ProjectId,
    id: Uuid,
) -> Result<Option<prospect::Model>, DbErr> {
    prospect::Entity::find_by_id(id)
        .filter(of(txn, project))
        .one(txn.conn())
        .await
}

/// Takes a prospect for the rest of the transaction and gives it as it is now.
pub(crate) async fn hold(
    txn: &TenantTxn,
    project: ProjectId,
    id: Uuid,
) -> Result<Option<prospect::Model>, DbErr> {
    let held = prospect::Entity::update_many()
        .col_expr(prospect::Column::State, Expr::col(prospect::Column::State))
        .filter(of(txn, project).add(prospect::Column::Id.eq(id)))
        .exec_with_returning(txn.conn())
        .await?;
    Ok(held.into_iter().next())
}

/// One page of the prospects, those found for the most reasons first, and how many there are.
pub(crate) async fn list(
    txn: &TenantTxn,
    project: ProjectId,
    which: &Which,
    limit: u64,
    offset: u64,
) -> Result<(Vec<prospect::Model>, u64), DbErr> {
    use prospect::Column as C;
    let of_kind = |kind: ReasonKind| {
        let kind = vec![kind.as_str().to_owned()];
        Expr::col(C::ReasonKinds).contains(kind)
    };
    let wanted = of(txn, project)
        .add_option(which.state.map(|state| C::State.eq(state)))
        .add_option(which.reason.map(of_kind))
        .add_option(which.host.as_ref().map(|host| C::Host.eq(host)));
    let found = prospect::Entity::find().filter(wanted);
    let total = found.clone().count(txn.conn()).await?;
    let rows = found
        .order_by_desc(C::ReasonCount)
        .order_by_desc(C::UpdatedAt)
        .order_by_asc(C::Address)
        .limit(limit)
        .offset(offset)
        .all(txn.conn())
        .await?;
    Ok((rows, total))
}

/// How many prospects of the project are in each state, whatever a list shows.
pub(crate) async fn counts(txn: &TenantTxn, project: ProjectId) -> Result<Counts, DbErr> {
    let states: Vec<(ProspectState, i64)> = prospect::Entity::find()
        .select_only()
        .column(prospect::Column::State)
        .column_as(prospect::Column::Id.count(), "prospects")
        .filter(of(txn, project))
        .group_by(prospect::Column::State)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let mut counts = Counts::default();
    for (state, count) in states {
        let count = u64::try_from(count).unwrap_or_default();
        match state {
            ProspectState::Open => counts.open = count,
            ProspectState::Shortlisted => counts.shortlisted = count,
            ProspectState::Skipped => counts.skipped = count,
        }
    }
    Ok(counts)
}

/// Adds new prospects and what is new of known ones. Whoever calls this holds the settings of the project. A prospect a
/// person decided on keeps its state.
pub(crate) async fn store(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: ProjectId,
    candidates: Vec<Candidate>,
) -> Result<Stored, DbErr> {
    let mut stored = Stored::default();
    let mut candidates = candidates.into_iter();
    loop {
        let batch: Vec<Candidate> = candidates.by_ref().take(BATCH).collect();
        if batch.is_empty() {
            return Ok(stored);
        }
        let done = store_batch(cx, txn, project, batch).await?;
        stored.added += done.added;
        stored.updated += done.updated;
    }
}

async fn store_batch(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: ProjectId,
    batch: Vec<Candidate>,
) -> Result<Stored, DbErr> {
    let keys = batch.iter().map(|one| address_key(&one.address));
    let rows = prospect::Entity::find()
        .filter(of(txn, project).add(prospect::Column::AddressKey.is_in(keys)))
        .all(txn.conn())
        .await?;
    let rows = rows.into_iter().map(|row| (row.address.clone(), row));
    let rows: HashMap<String, prospect::Model> = rows.collect();
    let mut stored = Stored::default();
    let mut fresh = Vec::new();
    for candidate in batch {
        let Some(row) = rows.get(&candidate.address) else {
            fresh.push(new_row(cx, txn, project, candidate));
            continue;
        };
        if add_to(cx, txn, project, row, &candidate).await? {
            stored.updated += 1;
        }
    }
    if fresh.is_empty() {
        return Ok(stored);
    }
    let an_address = [prospect::Column::ProjectId, prospect::Column::AddressKey];
    let once = OnConflict::columns(an_address).do_nothing().to_owned();
    stored.added = prospect::Entity::insert_many(fresh)
        .on_conflict(once)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(stored)
}

fn new_row(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: ProjectId,
    candidate: Candidate,
) -> prospect::ActiveModel {
    let now = cx.now();
    let mut row = prospect::ActiveModel {
        id: Set(cx.ids().next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(project.uuid()),
        address_key: Set(address_key(&candidate.address)),
        address: Set(candidate.address.clone()),
        host: Set(candidate.host.clone()),
        state: Set(ProspectState::Open),
        skip_reason: Set(None),
        contacts: Set(None),
        contacts_state: Set(None),
        contacts_checked_at: Set(None),
        created_at: Set(now),
        updated_at: Set(now),
        ..Default::default()
    };
    let first = Known::first(candidate);
    with_reasons(&mut row, first.reasons);
    row.reading = Set(first.reading.map(LatestReading));
    row.title = Set(first.title);
    row
}

/// Adds what a candidate brings to a known prospect. False when it brings nothing: a prospect only gains reasons and
/// newer readings, so one that held it all still does.
async fn add_to(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: ProjectId,
    row: &prospect::Model,
    candidate: &Candidate,
) -> Result<bool, DbErr> {
    let before = known(row);
    if before.with(candidate) == before {
        return Ok(false);
    }
    let Some(row) = hold(txn, project, row.id).await? else {
        return Ok(false);
    };
    let before = known(&row);
    let after = before.with(candidate);
    if after == before {
        return Ok(false);
    }
    let mut change = prospect::ActiveModel {
        id: Set(row.id),
        title: Set(after.title),
        reading: Set(after.reading.map(LatestReading)),
        updated_at: Set(cx.now()),
        ..Default::default()
    };
    with_reasons(&mut change, after.reasons);
    write(txn, change).await?;
    Ok(true)
}

/// Keeps a new reading of a prospect and what follows from it. Nothing when the prospect is gone.
pub(crate) async fn keep_reading(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: ProjectId,
    id: Uuid,
    reading: Reading,
    title: Option<String>,
) -> Result<Option<prospect::Model>, DbErr> {
    let Some(row) = hold(txn, project, id).await? else {
        return Ok(None);
    };
    let mut change = prospect::ActiveModel {
        id: Set(row.id),
        title: Set(title.or(row.title)),
        updated_at: Set(cx.now()),
        ..Default::default()
    };
    with_reasons(&mut change, reading_reasons(row.reasons.0, Some(&reading)));
    change.reading = Set(Some(LatestReading(reading)));
    write(txn, change).await.map(Some)
}

/// Keeps the ways a page shows to reach whoever runs it. Nothing when the prospect is gone.
pub(crate) async fn keep_contacts(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: ProjectId,
    id: Uuid,
    state: PageState,
    contacts: Vec<ContactPoint>,
) -> Result<Option<prospect::Model>, DbErr> {
    let change = prospect::ActiveModel {
        contacts: Set(Some(Contacts(contacts))),
        contacts_state: Set(Some(state)),
        contacts_checked_at: Set(Some(cx.now())),
        ..Default::default()
    };
    let kept = prospect::Entity::update_many()
        .set(change)
        .filter(of(txn, project).add(prospect::Column::Id.eq(id)))
        .exec_with_returning(txn.conn())
        .await?;
    Ok(kept.into_iter().next())
}

/// Puts a prospect back or on the shortlist.
pub(crate) async fn put(
    cx: &ModuleContext,
    txn: &TenantTxn,
    id: Uuid,
    state: ProspectState,
) -> Result<prospect::Model, DbErr> {
    let change = prospect::ActiveModel {
        id: Set(id),
        state: Set(state),
        skip_reason: Set(None),
        updated_at: Set(cx.now()),
        ..Default::default()
    };
    write(txn, change).await
}

/// Skips prospects with the reason and gives them as they are then. The pitches that could still be sent to them are
/// closed with the same reason.
pub(crate) async fn skip(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: ProjectId,
    which: Condition,
    reason: &str,
) -> Result<Vec<prospect::Model>, DbErr> {
    let change = prospect::ActiveModel {
        state: Set(ProspectState::Skipped),
        skip_reason: Set(Some(reason.to_owned())),
        updated_at: Set(cx.now()),
        ..Default::default()
    };
    let skipped = prospect::Entity::update_many()
        .set(change)
        .filter(of(txn, project).add(which))
        .exec_with_returning(txn.conn())
        .await?;
    let ids = skipped.iter().map(|row| row.id).collect();
    pitches::skip_with_prospects(cx, txn, ids, reason).await?;
    Ok(skipped)
}

/// The prospects of the project nobody skipped.
pub(crate) async fn not_skipped(
    txn: &TenantTxn,
    project: ProjectId,
    state: Option<ProspectState>,
) -> Result<Vec<prospect::Model>, DbErr> {
    let wanted = match state {
        Some(state) => prospect::Column::State.eq(state),
        None => prospect::Column::State.ne(ProspectState::Skipped),
    };
    prospect::Entity::find()
        .filter(of(txn, project).add(wanted))
        .all(txn.conn())
        .await
}

/// The address of the site that is on the shortlist already, apart from this one.
pub(crate) async fn shortlisted_beside(
    txn: &TenantTxn,
    row: &prospect::Model,
) -> Result<Option<String>, DbErr> {
    let other = prospect::Entity::find()
        .filter(prospect::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(prospect::Column::ProjectId.eq(row.project_id))
        .filter(prospect::Column::Host.eq(&row.host))
        .filter(prospect::Column::State.eq(ProspectState::Shortlisted))
        .filter(prospect::Column::Id.ne(row.id))
        .one(txn.conn())
        .await?;
    Ok(other.map(|other| other.address))
}
