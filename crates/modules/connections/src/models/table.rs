// SPDX-License-Identifier: Apache-2.0
//! What the owners chose: one row for the workspace, and one for each project that differs from it. Both are read with
//! one query, whichever project asks.

use std::collections::BTreeMap;

use ever_pinler_connections_api::models::{Choice, Choices, ModelName, ModelPrice, Work};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, TenantTxn, Txn, create_workspace_table};
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Index, OnConflict, Table};
use sea_orm::{FromJsonQueryResult, IntoActiveModel as _};
use sea_orm_migration::schema::{
    boolean, json_binary, json_binary_null, timestamp_with_time_zone, uuid, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

pub(crate) const TABLE: TableName = TableName::from_static("connections_models");

/// The lines, by the kind of work.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Lines(pub(crate) BTreeMap<Work, Choice>);

/// The models that may be used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Allowed(pub(crate) Vec<ModelName>);

/// What one model costs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PriceLine {
    pub(crate) name: ModelName,
    pub(crate) price: ModelPrice,
}

/// What an owner wrote about the cost.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Prices(pub(crate) Vec<PriceLine>);

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
#[sea_orm(table_name = "connections_models")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    /// The project, or the workspace itself.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    #[sea_orm(column_type = "JsonBinary")]
    pub(crate) lines: Lines,
    /// None: every connected model. The row of a project has no list, no switch and no price.
    #[sea_orm(column_type = "JsonBinary", nullable)]
    pub(crate) allowed: Option<Allowed>,
    pub(crate) only_free: bool,
    #[sea_orm(column_type = "JsonBinary")]
    pub(crate) prices: Prices,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) changed_at: OffsetDateTime,
    /// None in an installation without accounts.
    pub(crate) changed_by: Option<Uuid>,
}

impl ActiveModelBehavior for ActiveModel {}

/// The row of the workspace and that of the project, when somebody saved one.
pub(crate) async fn rows(
    txn: &TenantTxn,
    project: Option<ProjectId>,
) -> Result<(Option<Model>, Option<Model>), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let wanted = std::iter::once(workspace).chain(project.map(|project| project.0));
    let rows = Entity::find()
        .filter(Column::WorkspaceId.eq(workspace))
        .filter(Column::Id.is_in(wanted))
        .all(txn.conn())
        .await?;
    let (of_workspace, of_project): (Vec<Model>, Vec<Model>) =
        rows.into_iter().partition(|row| row.id == workspace);
    Ok((
        of_workspace.into_iter().next(),
        of_project.into_iter().next(),
    ))
}

/// Everything that counts for a question about this project.
pub(crate) async fn choices(txn: &TenantTxn, project: Option<ProjectId>) -> Result<Choices, DbErr> {
    let (workspace, project) = rows(txn, project).await?;
    Ok(together(workspace.as_ref(), project.as_ref()))
}

/// Both rows as the rules read them.
pub(crate) fn together(workspace: Option<&Model>, project: Option<&Model>) -> Choices {
    let lines = |row: Option<&Model>| row.map_or_else(BTreeMap::new, |row| row.lines.0.clone());
    let prices = workspace.map_or(&[][..], |row| row.prices.0.as_slice());
    Choices {
        workspace: lines(workspace),
        project: lines(project),
        allowed: workspace.and_then(|row| Some(row.allowed.as_ref()?.0.clone())),
        only_free: workspace.is_some_and(|row| row.only_free),
        prices: prices
            .iter()
            .map(|line| (line.name.clone(), line.price))
            .collect(),
    }
}

/// Saves a row in place of the one before.
pub(crate) async fn save(txn: &TenantTxn, row: Model) -> Result<(), DbErr> {
    let one_before = OnConflict::columns([Column::WorkspaceId, Column::Id])
        .update_columns([
            Column::Lines,
            Column::Allowed,
            Column::OnlyFree,
            Column::Prices,
            Column::ChangedAt,
            Column::ChangedBy,
        ])
        .to_owned();
    Entity::insert(row.into_active_model())
        .on_conflict(one_before)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

/// Every row of one workspace, for the host.
pub(crate) async fn all_of(txn: &Txn, workspace: WorkspaceId) -> Result<Vec<Model>, DbErr> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(workspace.uuid()))
        .all(txn.conn())
        .await
}

/// Erases the rows of one workspace, for the host.
pub(crate) async fn erase(txn: &Txn, workspace: WorkspaceId) -> Result<(), DbErr> {
    Entity::delete_many()
        .filter(Column::WorkspaceId.eq(workspace.uuid()))
        .exec(txn.conn())
        .await
        .map(drop)
}

pub(crate) struct CreateModels;

impl MigrationName for CreateModels {
    fn name(&self) -> &'static str {
        "m0002_models"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateModels {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let models = Table::create()
            .table(Entity)
            .col(uuid(Column::Id))
            .col(json_binary(Column::Lines))
            .col(json_binary_null(Column::Allowed))
            .col(boolean(Column::OnlyFree))
            .col(json_binary(Column::Prices))
            .col(timestamp_with_time_zone(Column::ChangedAt))
            .col(uuid_null(Column::ChangedBy))
            .primary_key(Index::create().col(Column::WorkspaceId).col(Column::Id))
            .to_owned();
        create_workspace_table(manager, models).await
    }
}
