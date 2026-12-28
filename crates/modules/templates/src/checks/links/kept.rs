// SPDX-License-Identifier: Apache-2.0
//! What is kept of each address.

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::Condition;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{ExprTrait as _, OnConflict};
use time::{Duration, OffsetDateTime};

use super::count::forget;
use super::open::Answer;
use super::{Address, Known, Stands};
use crate::tables::link;

/// An answer this young is not asked for again.
const FRESH: Duration = Duration::minutes(1);
/// An address no text asked for that long is forgotten.
const FORGOTTEN: Duration = Duration::days(90);

/// What is known of these addresses.
pub(crate) async fn known(
    txn: &TenantTxn,
    project: ProjectId,
    addresses: &[Address],
) -> Result<Known, DbErr> {
    let keys = addresses.iter().map(|one| one.key.as_str());
    let rows = of_project(txn, project).filter(link::Column::AddressKey.is_in(keys));
    let rows = rows.all(txn.conn()).await?.into_iter();
    Ok(rows.map(|row| (row.address_key.clone(), row)).collect())
}

/// Asks for a try of these addresses. Those with a fresh answer, those whose try has not ended and those that nobody opens
/// are left out. `false`: nothing is left for the job of this try.
pub(crate) async fn ask(
    txn: &TenantTxn,
    project: ProjectId,
    addresses: &[Address],
    try_id: Uuid,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    let known = known(txn, project, addresses).await?;
    let is_fresh = |row: &link::Model| row.tried_at.is_some_and(|tried| now - tried < FRESH);
    let waits = |one: &&Address| {
        let is_over = |row| Stands::of(row, now) == Stands::Over;
        let row = known.get(&one.key);
        !one.is_left_alone && row.is_none_or(|row| !is_fresh(row) && is_over(row))
    };
    let rows: Vec<link::ActiveModel> = addresses
        .iter()
        .filter(waits)
        .map(|one| link::ActiveModel {
            workspace_id: Set(txn.scope().workspace().uuid()),
            project_id: Set(project.uuid()),
            address_key: Set(one.key.clone()),
            address: Set(one.page.clone()),
            asked_at: Set(now),
            try_id: Set(try_id),
            later_at: Set(None),
            state: Set(None),
            status: Set(None),
            why_not: Set(None),
            led_to: Set(None),
            tried_at: Set(None),
        })
        .collect();
    if rows.is_empty() {
        return Ok(false);
    }
    forget(txn, project.uuid(), now).await?;
    link::Entity::delete_many()
        .filter(link::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(link::Column::ProjectId.eq(project.uuid()))
        .filter(link::Column::AskedAt.lt(now - FORGOTTEN))
        .exec(txn.conn())
        .await?;
    // The last answer stays until there is another one.
    let asked_again = OnConflict::columns([
        link::Column::WorkspaceId,
        link::Column::ProjectId,
        link::Column::AddressKey,
    ])
    .update_columns([
        link::Column::AskedAt,
        link::Column::TryId,
        link::Column::LaterAt,
    ])
    .to_owned();
    let rows = link::Entity::insert_many(rows).on_conflict(asked_again);
    rows.exec_without_returning(txn.conn()).await?;
    Ok(true)
}

/// The addresses of a try that wait for an answer.
pub(super) async fn waiting(txn: &TenantTxn, try_id: Uuid) -> Result<Vec<link::Model>, DbErr> {
    let unanswered = Condition::any()
        .add(link::Column::TriedAt.is_null())
        .add(Expr::col(link::Column::TriedAt).lt(Expr::col(link::Column::AskedAt)));
    link::Entity::find()
        .filter(link::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(link::Column::TryId.eq(try_id))
        .filter(unanswered)
        .all(txn.conn())
        .await
}

/// Keeps what answered, unless a later try took the address over.
pub(super) async fn answered(
    txn: &TenantTxn,
    asked: &link::Model,
    answer: Answer,
    at: OffsetDateTime,
) -> Result<(), DbErr> {
    let values = link::ActiveModel {
        state: Set(Some(answer.state)),
        status: Set(answer.status.map(i32::from)),
        why_not: Set(answer.why_not),
        led_to: Set(answer.led_to),
        tried_at: Set(Some(at)),
        later_at: Set(None),
        ..Default::default()
    };
    note(txn, asked, values).await
}

/// Keeps when there is room for a try.
pub(super) async fn put_off(
    txn: &TenantTxn,
    asked: &link::Model,
    later: OffsetDateTime,
) -> Result<(), DbErr> {
    let values = link::ActiveModel {
        later_at: Set(Some(later)),
        ..Default::default()
    };
    note(txn, asked, values).await
}

async fn note(
    txn: &TenantTxn,
    asked: &link::Model,
    values: link::ActiveModel,
) -> Result<(), DbErr> {
    link::Entity::update_many()
        .set(values)
        .filter(link::Column::WorkspaceId.eq(asked.workspace_id))
        .filter(link::Column::ProjectId.eq(asked.project_id))
        .filter(link::Column::AddressKey.eq(asked.address_key.as_str()))
        .filter(link::Column::TryId.eq(asked.try_id))
        .exec(txn.conn())
        .await?;
    Ok(())
}

fn of_project(txn: &TenantTxn, project: ProjectId) -> Select<link::Entity> {
    link::Entity::find()
        .filter(link::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(link::Column::ProjectId.eq(project.uuid()))
}
