// SPDX-License-Identifier: Apache-2.0
//! What a workspace saved about a module or a plugin: one row for each part it changed.

use ever_pinler_core::name::PartId;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn, create_workspace_table};
use ever_pinler_vault::Sealed;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Index, OnConflict, Table};
use sea_orm::{ActiveValue, FromJsonQueryResult};
use sea_orm_migration::schema::{
    binary_null, boolean_null, json_binary, text, timestamp_with_time_zone,
    timestamp_with_time_zone_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use time::OffsetDateTime;

use crate::records::{SavedAccount, SavedPart, SavedParts};

pub(crate) const TABLE: &str = "host_parts";

/// The settings somebody chose, by the names of their fields.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Chosen(pub(crate) Map<String, Value>);

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "host_parts")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) part: String,
    /// None: nobody chose.
    pub(crate) is_on: Option<bool>,
    #[sea_orm(column_type = "JsonBinary")]
    pub(crate) settings: Chosen,
    pub(crate) sealed_account: Option<Vec<u8>>,
    pub(crate) account_saved_at: Option<OffsetDateTime>,
    pub(crate) changed_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}

impl From<Model> for SavedPart {
    fn from(row: Model) -> Self {
        let sealed = row.sealed_account.zip(row.account_saved_at);
        Self {
            on: row.is_on,
            settings: row.settings.0,
            account: sealed.map(|(sealed, saved_at)| SavedAccount {
                sealed: Sealed(sealed),
                saved_at,
            }),
            more: Vec::new(),
        }
    }
}

/// What a change writes. The rest of the row stays.
pub(crate) enum Change {
    Switch(bool),
    Settings(Map<String, Value>),
    Account(Option<Sealed>),
}

/// Everything a workspace saved. A row of a part with a name this build cannot read is left alone.
pub(crate) async fn all(txn: &TenantTxn) -> Result<SavedParts, DbErr> {
    let rows = Entity::find()
        .filter(Column::WorkspaceId.eq(workspace(txn.scope())))
        .all(txn.conn())
        .await?;
    let parts = rows.into_iter().filter_map(|row| {
        let part = PartId::parse(row.part.as_str()).ok()?;
        Some((part, SavedPart::from(row)))
    });
    Ok(parts.collect())
}

/// What a workspace saved about one part. Nobody else changes it until the transaction ends.
pub(crate) async fn held(
    txn: &TenantTxn,
    part: &PartId,
    now: OffsetDateTime,
) -> Result<SavedPart, DbErr> {
    write(txn, untouched(txn, part, now), &[]).await?;
    let row = Entity::find_by_id((workspace(txn.scope()), part.to_string()))
        .one(txn.conn())
        .await?;
    Ok(row.map_or_default(SavedPart::from))
}

/// Writes a change.
pub(crate) async fn change(
    txn: &TenantTxn,
    part: &PartId,
    change: Change,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let mut row = untouched(txn, part, now);
    let written: &[Column] = match change {
        Change::Switch(on) => {
            row.is_on = ActiveValue::Set(Some(on));
            &[Column::IsOn]
        }
        Change::Settings(settings) => {
            row.settings = ActiveValue::Set(Chosen(settings));
            &[Column::Settings]
        }
        Change::Account(sealed) => {
            row.account_saved_at = ActiveValue::Set(sealed.as_ref().map(|_| now));
            row.sealed_account = ActiveValue::Set(sealed.map(|sealed| sealed.0));
            &[Column::SealedAccount, Column::AccountSavedAt]
        }
    };
    write(txn, row, written).await
}

fn workspace(scope: &TenantScope) -> Uuid {
    scope.workspace().uuid()
}

fn untouched(txn: &TenantTxn, part: &PartId, now: OffsetDateTime) -> ActiveModel {
    ActiveModel {
        workspace_id: ActiveValue::Set(workspace(txn.scope())),
        part: ActiveValue::Set(part.to_string()),
        is_on: ActiveValue::Set(None),
        settings: ActiveValue::Set(Chosen::default()),
        sealed_account: ActiveValue::Set(None),
        account_saved_at: ActiveValue::Set(None),
        changed_at: ActiveValue::Set(now),
    }
}

/// Adds the row, or writes these columns of the one that is there.
async fn write(txn: &TenantTxn, row: ActiveModel, columns: &[Column]) -> Result<(), DbErr> {
    let written = columns.iter().copied().chain([Column::ChangedAt]);
    let there_already = OnConflict::columns([Column::WorkspaceId, Column::Part])
        .update_columns(written)
        .to_owned();
    Entity::insert(row)
        .on_conflict(there_already)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

pub(crate) struct CreateParts;

impl MigrationName for CreateParts {
    fn name(&self) -> &'static str {
        "m0001_parts"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateParts {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let parts = Table::create()
            .table(Entity)
            .col(text(Column::Part))
            .col(boolean_null(Column::IsOn))
            .col(json_binary(Column::Settings))
            .col(binary_null(Column::SealedAccount))
            .col(timestamp_with_time_zone_null(Column::AccountSavedAt))
            .col(timestamp_with_time_zone(Column::ChangedAt))
            .primary_key(Index::create().col(Column::WorkspaceId).col(Column::Part))
            .to_owned();
        create_workspace_table(manager, parts).await
    }
}
