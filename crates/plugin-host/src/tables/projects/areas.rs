// SPDX-License-Identifier: Apache-2.0
//! The areas somebody added to the menu of a project, hid from it, or used: one row each.

use std::collections::BTreeMap;

use ever_pinler_db::{DbErr, TenantTxn, create_workspace_table};
use sea_orm::ActiveValue;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{ExprTrait as _, Index, OnConflict, Table};
use sea_orm_migration::SchemaManager;
use sea_orm_migration::schema::{
    boolean, text, timestamp_with_time_zone, timestamp_with_time_zone_null, uuid,
};
use time::OffsetDateTime;

use crate::records::SavedArea;

pub(crate) const TABLE: &str = "host_project_areas";

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "host_project_areas")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) area: String,
    /// False: somebody hid it, and only a person brings it back.
    pub(crate) in_menu: bool,
    pub(crate) first_used_at: Option<OffsetDateTime>,
    pub(crate) changed_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}

impl From<Model> for SavedArea {
    fn from(row: Model) -> Self {
        Self {
            in_menu: row.in_menu,
            first_used_at: row.first_used_at,
        }
    }
}

/// The areas of a project that have a row, by their ids.
pub(crate) async fn of(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<BTreeMap<String, SavedArea>, DbErr> {
    let rows = Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
        .all(txn.conn())
        .await?;
    let areas = rows
        .into_iter()
        .map(|row| (row.area.clone(), SavedArea::from(row)));
    Ok(areas.collect())
}

/// Puts an area into the menu of a project, or hides it. When it was used for the first time stays.
pub(crate) async fn show(
    txn: &TenantTxn,
    project: Uuid,
    area: &str,
    in_menu: bool,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let mut shown = key();
    shown.update_columns([Column::InMenu, Column::ChangedAt]);
    let row = row(txn, project, area, in_menu, None, now);
    write(txn, row, shown).await
}

/// Notes that an area was used, which brings it into the menu. One that somebody hid stays hidden, and a second use
/// changes nothing.
pub(crate) async fn used(
    txn: &TenantTxn,
    project: Uuid,
    area: &str,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let never_used = Expr::col((Entity, Column::FirstUsedAt)).is_null();
    let mut first = key();
    first
        .update_column(Column::FirstUsedAt)
        .action_and_where(never_used);
    let row = row(txn, project, area, true, Some(now), now);
    write(txn, row, first).await
}

fn key() -> OnConflict {
    OnConflict::columns([Column::WorkspaceId, Column::ProjectId, Column::Area])
}

fn row(
    txn: &TenantTxn,
    project: Uuid,
    area: &str,
    in_menu: bool,
    first_used_at: Option<OffsetDateTime>,
    now: OffsetDateTime,
) -> ActiveModel {
    ActiveModel {
        workspace_id: ActiveValue::Set(txn.scope().workspace().uuid()),
        project_id: ActiveValue::Set(project),
        area: ActiveValue::Set(area.to_owned()),
        in_menu: ActiveValue::Set(in_menu),
        first_used_at: ActiveValue::Set(first_used_at),
        changed_at: ActiveValue::Set(now),
    }
}

/// Adds the row, or does what the conflict says with the one that is there.
async fn write(txn: &TenantTxn, row: ActiveModel, there_already: OnConflict) -> Result<(), DbErr> {
    Entity::insert(row)
        .on_conflict(there_already)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

pub(super) async fn create(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let areas = Table::create()
        .table(Entity)
        .col(uuid(Column::ProjectId))
        .col(text(Column::Area))
        .col(boolean(Column::InMenu))
        .col(timestamp_with_time_zone_null(Column::FirstUsedAt))
        .col(timestamp_with_time_zone(Column::ChangedAt))
        .primary_key(
            Index::create()
                .col(Column::WorkspaceId)
                .col(Column::ProjectId)
                .col(Column::Area),
        )
        .to_owned();
    create_workspace_table(manager, areas).await
}
