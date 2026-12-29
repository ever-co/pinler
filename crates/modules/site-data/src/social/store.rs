// SPDX-License-Identifier: Apache-2.0
//! Social accounts belong to a project. Every project draws from the same workspace allowance.
//! All changes here commit before the worker calls a source.

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_social_source_api::Post;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{OnConflict, SelectStatement};
use sea_orm::{QueryOrder, QuerySelect, QueryTrait};
use time::{Date, OffsetDateTime};

use super::tables::{budget, post, profile, reading};

const MAX_PROFILES: u64 = 100;
const MICROS_PER_CENT: i64 = 10_000;

fn workspace(txn: &TenantTxn) -> Uuid {
    txn.scope().workspace().uuid()
}

/// A profile may have been read before the worker called the provider. Never attach it to a different tenant.
fn check_owner(txn: &TenantTxn, account: &profile::Model) -> Result<(), DbErr> {
    if account.workspace_id != workspace(txn) {
        return Err(DbErr::RecordNotFound(
            "a social account in this workspace".to_owned(),
        ));
    }
    Ok(())
}

fn active(txn: &TenantTxn) -> sea_orm::Select<profile::Entity> {
    profile::Entity::find()
        .filter(profile::Column::WorkspaceId.eq(workspace(txn)))
        .filter(profile::Column::Active.eq(true))
}

/// A stopped profile and all its data stay out of reports.
fn included(txn: &TenantTxn, project: Uuid) -> SelectStatement {
    active(txn)
        .select_only()
        .column(profile::Column::Id)
        .filter(profile::Column::ProjectId.eq(project))
        .into_query()
}

pub(crate) async fn active_ids(txn: &TenantTxn) -> Result<Vec<Uuid>, DbErr> {
    active(txn)
        .select_only()
        .column(profile::Column::Id)
        .order_by_asc(profile::Column::Id)
        .into_tuple()
        .all(txn.conn())
        .await
}

pub(crate) async fn profiles(txn: &TenantTxn, project: Uuid) -> Result<Vec<profile::Model>, DbErr> {
    active(txn)
        .filter(profile::Column::ProjectId.eq(project))
        .order_by_asc(profile::Column::Network)
        .order_by_asc(profile::Column::Handle)
        .all(txn.conn())
        .await
}

pub(crate) async fn profile(txn: &TenantTxn, id: Uuid) -> Result<Option<profile::Model>, DbErr> {
    active(txn)
        .filter(profile::Column::Id.eq(id))
        .one(txn.conn())
        .await
}

pub(crate) async fn readings(
    txn: &TenantTxn,
    project: Uuid,
    since: Date,
) -> Result<Vec<reading::Model>, DbErr> {
    use reading::Column as C;
    reading::Entity::find()
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::ProjectId.eq(project))
        .filter(C::Day.gte(since))
        .filter(C::ProfileId.in_subquery(included(txn, project)))
        .order_by_asc(C::Day)
        .order_by_asc(C::ProfileId)
        .all(txn.conn())
        .await
}

pub(crate) async fn posts(
    txn: &TenantTxn,
    project: Uuid,
    since: OffsetDateTime,
) -> Result<Vec<post::Model>, DbErr> {
    use post::Column as C;
    post::Entity::find()
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::ProjectId.eq(project))
        .filter(C::Published.gte(since))
        .filter(C::ProfileId.in_subquery(included(txn, project)))
        .order_by_desc(C::Published)
        .order_by_asc(C::Id)
        .all(txn.conn())
        .await
}

/// A competing update waits for the current transaction, then sees the new state or a stopped profile.
pub(crate) async fn lock(txn: &TenantTxn, id: Uuid) -> Result<Option<profile::Model>, DbErr> {
    use profile::Column as C;
    let held = profile::Entity::update_many()
        .col_expr(C::UpdatedAt, Expr::col(C::UpdatedAt))
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::Id.eq(id))
        .filter(C::Active.eq(true))
        .exec_with_returning(txn.conn())
        .await?;
    Ok(held.into_iter().next())
}

/// The workspace budget row serializes all additions, even simultaneous first additions in different projects.
pub(crate) async fn add(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    project: Uuid,
    network: &str,
    handle: &str,
    competitor: Option<String>,
    now: OffsetDateTime,
) -> Result<Option<profile::Model>, DbErr> {
    use profile::Column as C;
    hold_budget(txn, ids, now).await?;
    if active(txn).count(txn.conn()).await? >= MAX_PROFILES {
        return Ok(None);
    }
    let existing = profile::Entity::find()
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::ProjectId.eq(project))
        .filter(C::Network.eq(network))
        .filter(C::Handle.eq(handle))
        .one(txn.conn())
        .await?;
    if let Some(mut found) = existing {
        if found.active {
            return Ok(None);
        }
        // Keep the last attempt and all page counters. Stopping cannot buy an extra read.
        found.active = true;
        found.paused = false;
        found.competitor = competitor;
        found.updated_at = now;
        save(txn, found.clone()).await?;
        return Ok(Some(found));
    }
    let new = profile::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(workspace(txn)),
        project_id: Set(project),
        network: Set(network.to_owned()),
        handle: Set(handle.to_owned()),
        competitor: Set(competitor),
        name: Set(None),
        followers: Set(None),
        active: Set(true),
        paused: Set(false),
        last_attempt: Set(None),
        last_success: Set(None),
        error: Set(None),
        progress: Set(Json::Null),
        created_at: Set(now),
        updated_at: Set(now),
    };
    new.insert(txn.conn()).await.map(Some)
}

/// Only the collection state and brand of a held row may change. Another handle has its own history.
pub(crate) async fn save(txn: &TenantTxn, row: profile::Model) -> Result<(), DbErr> {
    use profile::Column as C;
    check_owner(txn, &row)?;
    profile::Entity::update_many()
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::ProjectId.eq(row.project_id))
        .filter(C::Id.eq(row.id))
        .col_expr(C::Competitor, Expr::val(row.competitor))
        .col_expr(C::Name, Expr::val(row.name))
        .col_expr(C::Followers, Expr::val(row.followers))
        .col_expr(C::Active, Expr::val(row.active))
        .col_expr(C::Paused, Expr::val(row.paused))
        .col_expr(C::LastAttempt, Expr::val(row.last_attempt))
        .col_expr(C::LastSuccess, Expr::val(row.last_success))
        .col_expr(C::Error, Expr::val(row.error))
        .col_expr(C::Progress, Expr::val(row.progress))
        .col_expr(C::UpdatedAt, Expr::val(row.updated_at))
        .exec(txn.conn())
        .await
        .map(drop)
}

pub(crate) async fn record(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    account: &profile::Model,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    use reading::Column as C;
    check_owner(txn, account)?;
    let row = reading::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(workspace(txn)),
        project_id: Set(account.project_id),
        profile_id: Set(account.id),
        day: Set(now.date()),
        followers: Set(account.followers),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let again = OnConflict::columns([C::WorkspaceId, C::ProfileId, C::Day])
        .update_columns([C::Followers, C::UpdatedAt])
        .to_owned();
    reading::Entity::insert(row)
        .on_conflict(again)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

pub(crate) async fn upsert(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    account: &profile::Model,
    item: &Post,
    thread: Option<String>,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    use post::Column as C;
    check_owner(txn, account)?;
    let row = post::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(workspace(txn)),
        project_id: Set(account.project_id),
        profile_id: Set(account.id),
        external_id: Set(item.id.clone()),
        url: Set(item.url.clone()),
        text: Set(item.text.clone()),
        published: Set(item.published),
        views: Set(item.views),
        likes: Set(item.likes),
        comments: Set(item.comments),
        shares: Set(item.shares),
        reply: Set(thread.is_some()),
        thread: Set(thread),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let again = OnConflict::columns([C::WorkspaceId, C::ProfileId, C::ExternalId])
        .update_columns([
            C::Url,
            C::Text,
            C::Published,
            C::Views,
            C::Likes,
            C::Comments,
            C::Shares,
            C::Reply,
            C::Thread,
            C::UpdatedAt,
        ])
        .to_owned();
    post::Entity::insert(row)
        .on_conflict(again)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

/// Creating the row or touching the existing one holds it until commit, including the first day of a workspace.
async fn hold_budget(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    now: OffsetDateTime,
) -> Result<budget::Model, DbErr> {
    use budget::Column as C;
    let first = budget::ActiveModel {
        id: Set(ids.next()),
        daily_cents: Set(0),
        day: Set(now.date()),
        spent_micros: Set(0),
        halted: Set(false),
        workspace_id: Set(workspace(txn)),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let existing = OnConflict::column(C::WorkspaceId)
        .update_column(C::UpdatedAt)
        .to_owned();
    budget::Entity::insert(first)
        .on_conflict(existing)
        .exec_with_returning(txn.conn())
        .await
}

#[derive(Default)]
pub(super) struct Allowance {
    pub(super) cents: u32,
    pub(super) reserved: i64,
    pub(super) halted: bool,
}

pub(super) async fn allowance(txn: &TenantTxn, today: Date) -> Result<Allowance, DbErr> {
    let Some(row) = budget::Entity::find()
        .filter(budget::Column::WorkspaceId.eq(workspace(txn)))
        .one(txn.conn())
        .await?
    else {
        return Ok(Allowance::default());
    };
    Ok(Allowance {
        cents: u32::try_from(row.daily_cents).unwrap_or_default(),
        reserved: if row.day == today {
            row.spent_micros
        } else {
            0
        },
        halted: row.day == today && row.halted,
    })
}

pub(crate) async fn daily_cents(txn: &TenantTxn) -> Result<u32, DbErr> {
    let found = budget::Entity::find()
        .filter(budget::Column::WorkspaceId.eq(workspace(txn)))
        .one(txn.conn())
        .await?;
    Ok(found
        .and_then(|row| u32::try_from(row.daily_cents).ok())
        .unwrap_or_default())
}

pub(crate) async fn set_daily_cents(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    now: OffsetDateTime,
    cents: u32,
) -> Result<(), DbErr> {
    use budget::Column as C;
    hold_budget(txn, ids, now).await?;
    budget::Entity::update_many()
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .col_expr(C::DailyCents, Expr::val(i64::from(cents)))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// Every request is charged before sending it. A timeout cannot make its allowance available twice.
pub(crate) async fn reserve(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    now: OffsetDateTime,
    cost: u32,
) -> Result<bool, DbErr> {
    use budget::Column as C;
    let budget = hold_budget(txn, ids, now).await?;
    let today = now.date();
    if budget.day > today || (budget.day == today && budget.halted) {
        return Ok(false);
    }
    let used = if budget.day == today {
        budget.spent_micros
    } else {
        0
    };
    let total = used.saturating_add(i64::from(cost));
    if budget.daily_cents == 0 || total > budget.daily_cents.saturating_mul(MICROS_PER_CENT) {
        return Ok(false);
    }
    let updated = budget::Entity::update_many()
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .col_expr(C::Day, Expr::val(today))
        .col_expr(C::SpentMicros, Expr::val(total))
        .col_expr(C::Halted, Expr::val(false))
        .exec(txn.conn())
        .await?;
    Ok(updated.rows_affected == 1)
}

pub(crate) async fn halt(txn: &TenantTxn, now: OffsetDateTime) -> Result<(), DbErr> {
    use budget::Column as C;
    budget::Entity::update_many()
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::Day.eq(now.date()))
        .col_expr(C::Halted, Expr::val(true))
        .col_expr(C::UpdatedAt, Expr::val(now))
        .exec(txn.conn())
        .await
        .map(drop)
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
