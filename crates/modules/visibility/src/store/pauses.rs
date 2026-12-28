// SPDX-License-Identifier: Apache-2.0
//! The pause of a project: one row while it is paused. It stands apart from the brand, because a project asks its
//! engines before its brand is set.

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use time::OffsetDateTime;

use crate::tables::setup::pause;

/// Since when a project is paused, or none.
pub(crate) async fn paused_since(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<Option<OffsetDateTime>, DbErr> {
    let row = pause::Entity::find()
        .filter(pause::Column::ProjectId.eq(project))
        .one(txn.conn())
        .await?;
    Ok(row.map(|row| row.paused_at))
}

/// Pauses a project. One paused already keeps the time it was paused.
pub(crate) async fn pause(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    project: Uuid,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let row = pause::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(txn.scope().workspace().uuid()),
        project_id: Set(project),
        paused_at: Set(now),
        created_at: Set(now),
        updated_at: Set(now),
    };
    let once = OnConflict::columns([pause::Column::WorkspaceId, pause::Column::ProjectId])
        .do_nothing()
        .to_owned();
    pause::Entity::insert(row)
        .on_conflict(once)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(())
}

/// Ends the pause of a project. False: it was not paused.
pub(crate) async fn resume(txn: &TenantTxn, project: Uuid) -> Result<bool, DbErr> {
    let ended = pause::Entity::delete_many()
        .filter(pause::Column::ProjectId.eq(project))
        .exec(txn.conn())
        .await?;
    Ok(ended.rows_affected > 0)
}
