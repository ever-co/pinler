// SPDX-License-Identifier: Apache-2.0
//! What people want to do in a project: one row for each project that was asked.

use ever_pinler_db::{DbErr, TenantTxn, create_workspace_table};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Index, OnConflict, Table};
use sea_orm::{ActiveValue, FromJsonQueryResult};
use sea_orm_migration::SchemaManager;
use sea_orm_migration::schema::{
    json_binary, timestamp_with_time_zone, timestamp_with_time_zone_null, uuid,
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::records::SavedStart;

pub(crate) const TABLE: &str = "host_project_menus";

/// The ids of the answers somebody gave.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Answers(pub(crate) Vec<String>);

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "host_project_menus")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    #[sea_orm(column_type = "JsonBinary")]
    pub(crate) answers: Answers,
    /// None: the project was made with this menu, and nobody answered yet.
    pub(crate) chosen_at: Option<OffsetDateTime>,
    pub(crate) made_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}

impl From<Model> for SavedStart {
    fn from(row: Model) -> Self {
        Self {
            answers: row.answers.0,
            chosen_at: row.chosen_at,
        }
    }
}

/// What people want to do in a project. None: it has no row, so nobody was ever asked.
pub(crate) async fn of(txn: &TenantTxn, project: Uuid) -> Result<Option<SavedStart>, DbErr> {
    let key = (txn.scope().workspace().uuid(), project);
    let row = Entity::find_by_id(key).one(txn.conn()).await?;
    Ok(row.map(SavedStart::from))
}

/// Writes what people want to do. The day the row was made stays.
pub(crate) async fn save(
    txn: &TenantTxn,
    project: Uuid,
    start: SavedStart,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let row = ActiveModel {
        workspace_id: ActiveValue::Set(txn.scope().workspace().uuid()),
        project_id: ActiveValue::Set(project),
        answers: ActiveValue::Set(Answers(start.answers)),
        chosen_at: ActiveValue::Set(start.chosen_at),
        made_at: ActiveValue::Set(now),
    };
    let there_already = OnConflict::columns([Column::WorkspaceId, Column::ProjectId])
        .update_columns([Column::Answers, Column::ChosenAt])
        .to_owned();
    Entity::insert(row)
        .on_conflict(there_already)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

pub(super) async fn create(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let menus = Table::create()
        .table(Entity)
        .col(uuid(Column::ProjectId))
        .col(json_binary(Column::Answers))
        .col(timestamp_with_time_zone_null(Column::ChosenAt))
        .col(timestamp_with_time_zone(Column::MadeAt))
        .primary_key(
            Index::create()
                .col(Column::WorkspaceId)
                .col(Column::ProjectId),
        )
        .to_owned();
    create_workspace_table(manager, menus).await
}
