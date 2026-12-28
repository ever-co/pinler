// SPDX-License-Identifier: Apache-2.0
//! What the last check of each account found: whether the service took it, or refused it with a sentence. A check
//! older than the last save of its account says nothing about it any more, so a save needs no write here.

use std::collections::BTreeMap;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, TenantTxn, Txn, create_workspace_table};
use sea_orm::ActiveValue;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Index, OnConflict, Table};
use sea_orm_migration::schema::{text, text_null, timestamp_with_time_zone, uuid};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};
use serde::Serialize;
use time::OffsetDateTime;

pub(crate) const TABLE: TableName = TableName::from_static("connections_checks");

/// What the service said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize)]
#[sea_orm(rs_type = "String", db_type = "Text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub(crate) enum Verdict {
    /// It took the account.
    Works,
    /// It refused it.
    Refused,
}

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
#[sea_orm(table_name = "connections_checks")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    /// The account it is about.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    /// The plugin of the account.
    pub(crate) plugin: String,
    pub(crate) verdict: Verdict,
    /// Why it was refused. Never the words of the service, which could hold a key.
    #[sea_orm(column_type = "Text", nullable)]
    pub(crate) sentence: Option<String>,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) checked_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}

/// What a check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Finding {
    Works,
    Refused(String),
}

/// Every check of the workspace, by account.
pub(crate) async fn all(txn: &TenantTxn) -> Result<BTreeMap<Uuid, Model>, DbErr> {
    let rows = Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .all(txn.conn())
        .await?;
    Ok(rows.into_iter().map(|row| (row.id, row)).collect())
}

/// Writes down what a check of an account found, in place of what the one before found.
pub(crate) async fn record(
    txn: &TenantTxn,
    account: Uuid,
    plugin: &str,
    finding: Finding,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let (verdict, sentence) = match finding {
        Finding::Works => (Verdict::Works, None),
        Finding::Refused(sentence) => (Verdict::Refused, Some(sentence)),
    };
    let check = ActiveModel {
        workspace_id: ActiveValue::Set(txn.scope().workspace().uuid()),
        id: ActiveValue::Set(account),
        plugin: ActiveValue::Set(plugin.to_owned()),
        verdict: ActiveValue::Set(verdict),
        sentence: ActiveValue::Set(sentence),
        checked_at: ActiveValue::Set(now),
    };
    let one_before = OnConflict::columns([Column::WorkspaceId, Column::Id])
        .update_columns([
            Column::Plugin,
            Column::Verdict,
            Column::Sentence,
            Column::CheckedAt,
        ])
        .to_owned();
    Entity::insert(check)
        .on_conflict(one_before)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

/// Forgets every check of the accounts of a plugin, when its accounts are removed.
pub(crate) async fn forget(txn: &TenantTxn, plugin: &str) -> Result<(), DbErr> {
    Entity::delete_many()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::Plugin.eq(plugin))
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

/// Every migration of the module, in order.
pub(crate) fn migrations() -> Vec<Box<dyn MigrationTrait>> {
    vec![
        Box::new(CreateChecks),
        Box::new(crate::models::table::CreateModels),
    ]
}

struct CreateChecks;

impl MigrationName for CreateChecks {
    fn name(&self) -> &'static str {
        "m0001_checks"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateChecks {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let checks = Table::create()
            .table(Entity)
            .col(uuid(Column::Id))
            .col(text(Column::Plugin))
            .col(text(Column::Verdict))
            .col(text_null(Column::Sentence))
            .col(timestamp_with_time_zone(Column::CheckedAt))
            .primary_key(Index::create().col(Column::WorkspaceId).col(Column::Id))
            .to_owned();
        create_workspace_table(manager, checks).await
    }
}
