// SPDX-License-Identifier: Apache-2.0
//! The briefs as they are stored: one for each completed run that asked for one.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::sea_query::OnConflict;
use sea_orm::{
    ActiveValue, ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _,
    QuerySelect as _,
};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::tables::brief::{self, Column, Entity};

/// A brief to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NewBrief {
    pub(crate) id: Uuid,
    pub(crate) project: Uuid,
    pub(crate) run: Uuid,
    pub(crate) title: String,
    pub(crate) at: OffsetDateTime,
}

/// Stores the brief of a run, unless the run has one, and answers the brief the run has.
pub(crate) async fn keep(
    txn: &TenantTxn,
    workspace: Uuid,
    new: NewBrief,
) -> Result<Option<brief::Model>, DbErr> {
    let run = new.run;
    let row = brief::ActiveModel {
        workspace_id: ActiveValue::Set(workspace),
        id: ActiveValue::Set(new.id),
        project_id: ActiveValue::Set(new.project),
        run_id: ActiveValue::Set(new.run),
        title: ActiveValue::Set(new.title),
        created_at: ActiveValue::Set(new.at),
    };
    let once = OnConflict::columns([Column::WorkspaceId, Column::RunId])
        .do_nothing()
        .to_owned();
    Entity::insert(row)
        .on_conflict(once)
        .exec_without_returning(txn.conn())
        .await?;
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::RunId.eq(run))
        .one(txn.conn())
        .await
}

/// A page of the briefs of a project, the newest first.
pub(crate) async fn page(
    txn: &TenantTxn,
    project: Uuid,
    (limit, offset): (u64, u64),
) -> Result<Vec<brief::Model>, DbErr> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
        .order_by_desc(Column::CreatedAt)
        .order_by_desc(Column::Id)
        .limit(limit)
        .offset(offset)
        .all(txn.conn())
        .await
}
