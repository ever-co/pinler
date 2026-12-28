// SPDX-License-Identifier: Apache-2.0
//! The parts somebody switched in one project: one row each. A part without a row follows its workspace.

use std::collections::BTreeMap;

use ever_pinler_core::name::PartId;
use ever_pinler_db::{DbErr, TenantTxn, create_workspace_table};
use sea_orm::ActiveValue;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Index, OnConflict, Table};
use sea_orm_migration::SchemaManager;
use sea_orm_migration::schema::{boolean, text, timestamp_with_time_zone, uuid};
use time::OffsetDateTime;

pub(crate) const TABLE: &str = "host_project_parts";

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "host_project_parts")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) part: String,
    pub(crate) is_on: bool,
    pub(crate) changed_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}

/// The parts somebody switched in a project. A row of a part with a name this build cannot read is left alone.
pub(crate) async fn of(txn: &TenantTxn, project: Uuid) -> Result<BTreeMap<PartId, bool>, DbErr> {
    let rows = Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
        .all(txn.conn())
        .await?;
    let parts = rows.into_iter().filter_map(|row| {
        let part = PartId::parse(row.part.as_str()).ok()?;
        Some((part, row.is_on))
    });
    Ok(parts.collect())
}

/// Switches a part in one project.
pub(crate) async fn switch(
    txn: &TenantTxn,
    project: Uuid,
    part: &PartId,
    on: bool,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let row = ActiveModel {
        workspace_id: ActiveValue::Set(txn.scope().workspace().uuid()),
        project_id: ActiveValue::Set(project),
        part: ActiveValue::Set(part.to_string()),
        is_on: ActiveValue::Set(on),
        changed_at: ActiveValue::Set(now),
    };
    let key = [Column::WorkspaceId, Column::ProjectId, Column::Part];
    let there_already = OnConflict::columns(key)
        .update_columns([Column::IsOn, Column::ChangedAt])
        .to_owned();
    Entity::insert(row)
        .on_conflict(there_already)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

pub(super) async fn create(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let parts = Table::create()
        .table(Entity)
        .col(uuid(Column::ProjectId))
        .col(text(Column::Part))
        .col(boolean(Column::IsOn))
        .col(timestamp_with_time_zone(Column::ChangedAt))
        .primary_key(
            Index::create()
                .col(Column::WorkspaceId)
                .col(Column::ProjectId)
                .col(Column::Part),
        )
        .to_owned();
    create_workspace_table(manager, parts).await
}
