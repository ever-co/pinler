// SPDX-License-Identifier: Apache-2.0
//! What the check of saved settings found: one row for each plugin of a workspace, about its last change.

pub(crate) mod job;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::{PartId, TableName};
use ever_pinler_db::{DbErr, TenantTxn, Txn, create_workspace_table};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, Index, OnConflict, Query, Table};
use sea_orm::{ActiveValue, Condition};
use sea_orm_migration::schema::{
    text, text_null, timestamp_with_time_zone, timestamp_with_time_zone_null, uuid,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};
use serde::Serialize;
use time::OffsetDateTime;

pub(crate) const TABLE: TableName = TableName::from_static("platform_settings_checks");

/// How far a check is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize)]
#[sea_orm(rs_type = "String", db_type = "Text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub(crate) enum CheckState {
    /// The other service was not asked yet.
    Waiting,
    /// It took what was saved.
    Passed,
    /// It did not, or it could not be asked.
    Failed,
}

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
#[sea_orm(table_name = "platform_settings_checks")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) part: String,
    /// The check itself. Every change begins another one, so a late answer about an older change finds no row.
    pub(crate) id: Uuid,
    pub(crate) state: CheckState,
    #[sea_orm(column_type = "Text", nullable)]
    pub(crate) message: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    pub(crate) asked_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub(crate) checked_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}

/// What a check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Finding {
    Passed(Option<String>),
    Failed(String),
    /// There was nothing to ask.
    Nothing,
}

/// Every check of a workspace, by the id of its plugin.
pub(crate) async fn all(txn: &TenantTxn) -> Result<BTreeMap<String, Model>, DbErr> {
    let rows = Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .all(txn.conn())
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| (row.part.clone(), row))
        .collect())
}

/// The plugin a check is about, while the check waits.
pub(crate) async fn waiting(txn: &TenantTxn, id: Uuid) -> Result<Option<String>, DbErr> {
    let row = Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::Id.eq(id))
        .filter(Column::State.eq(CheckState::Waiting))
        .one(txn.conn())
        .await?;
    Ok(row.map(|row| row.part))
}

/// Begins a check. It takes the place of the one before.
pub(crate) async fn begin(
    txn: &TenantTxn,
    part: &PartId,
    id: Uuid,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let check = ActiveModel {
        workspace_id: ActiveValue::Set(txn.scope().workspace().uuid()),
        part: ActiveValue::Set(part.to_string()),
        id: ActiveValue::Set(id),
        state: ActiveValue::Set(CheckState::Waiting),
        message: ActiveValue::Set(None),
        asked_at: ActiveValue::Set(now),
        checked_at: ActiveValue::Set(None),
    };
    let one_before = OnConflict::columns([Column::WorkspaceId, Column::Part])
        .update_columns([
            Column::Id,
            Column::State,
            Column::Message,
            Column::AskedAt,
            Column::CheckedAt,
        ])
        .to_owned();
    Entity::insert(check)
        .on_conflict(one_before)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

/// Writes down what a check found. A check another one took the place of is left alone.
pub(crate) async fn finish(
    txn: &TenantTxn,
    id: Uuid,
    finding: Finding,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let of_workspace = Column::WorkspaceId.eq(txn.scope().workspace().uuid());
    let (state, message) = match finding {
        Finding::Passed(note) => (CheckState::Passed, note),
        Finding::Failed(sentence) => (CheckState::Failed, Some(sentence)),
        Finding::Nothing => {
            let check = Entity::delete_many()
                .filter(of_workspace)
                .filter(Column::Id.eq(id));
            return check.exec(txn.conn()).await.map(drop);
        }
    };
    Entity::update_many()
        .col_expr(Column::State, Expr::value(state))
        .col_expr(Column::Message, Expr::value(message))
        .col_expr(Column::CheckedAt, Expr::value(now))
        .filter(of_workspace)
        .filter(Column::Id.eq(id))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// Forgets the check of a plugin.
pub(crate) async fn forget(txn: &TenantTxn, part: &PartId) -> Result<(), DbErr> {
    Entity::delete_many()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::Part.eq(part.as_str()))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// Every check of one workspace, for the host.
pub(crate) async fn all_of(txn: &Txn, workspace: WorkspaceId) -> Result<Vec<Model>, DbErr> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(workspace.uuid()))
        .all(txn.conn())
        .await
}

/// Erases the checks of one workspace, for the host.
pub(crate) async fn erase(txn: &Txn, workspace: WorkspaceId) -> Result<(), DbErr> {
    Entity::delete_many()
        .filter(Column::WorkspaceId.eq(workspace.uuid()))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// Gives the checks of one workspace to another, for the host. Where both have one, the target keeps its own. A check
/// that still waits is not worth moving: its job asks about the workspace it was queued for.
pub(crate) async fn relocate(txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), DbErr> {
    let of_target = Query::select()
        .column(Column::Part)
        .from(Entity)
        .and_where(Column::WorkspaceId.eq(to.uuid()))
        .to_owned();
    let not_moved = Condition::any()
        .add(Column::Part.in_subquery(of_target))
        .add(Column::State.eq(CheckState::Waiting));
    Entity::delete_many()
        .filter(Column::WorkspaceId.eq(from.uuid()))
        .filter(not_moved)
        .exec(txn.conn())
        .await?;
    Entity::update_many()
        .col_expr(Column::WorkspaceId, Expr::value(to.uuid()))
        .filter(Column::WorkspaceId.eq(from.uuid()))
        .exec(txn.conn())
        .await
        .map(drop)
}

pub(crate) fn migrations() -> Vec<Box<dyn MigrationTrait>> {
    vec![Box::new(CreateChecks)]
}

struct CreateChecks;

impl MigrationName for CreateChecks {
    fn name(&self) -> &'static str {
        "m0001_settings_checks"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateChecks {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let checks = Table::create()
            .table(Entity)
            .col(text(Column::Part))
            .col(uuid(Column::Id))
            .col(text(Column::State))
            .col(text_null(Column::Message))
            .col(timestamp_with_time_zone(Column::AskedAt))
            .col(timestamp_with_time_zone_null(Column::CheckedAt))
            .primary_key(Index::create().col(Column::WorkspaceId).col(Column::Part))
            .to_owned();
        create_workspace_table(manager, checks).await
    }
}
