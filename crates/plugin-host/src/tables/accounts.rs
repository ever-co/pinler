// SPDX-License-Identifier: Apache-2.0
//! The accounts a workspace saved for a plugin beside its first one: one row each, sealed as the first one is.

use std::collections::BTreeMap;

use ever_pinler_core::name::PartId;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn, create_workspace_table};
use ever_pinler_vault::Sealed;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Index, OnConflict, Table};
use sea_orm::{ActiveValue, QueryOrder};
use sea_orm_migration::schema::{binary, text, timestamp_with_time_zone, uuid};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};
use time::OffsetDateTime;

use crate::records::{MoreAccount, SavedAccount};

pub(crate) const TABLE: &str = "host_part_accounts";

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "host_part_accounts")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) part: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) account_id: Uuid,
    pub(crate) label: String,
    pub(crate) sealed: Vec<u8>,
    pub(crate) saved_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}

impl From<Model> for MoreAccount {
    fn from(row: Model) -> Self {
        Self {
            id: row.account_id,
            label: row.label,
            account: SavedAccount {
                sealed: Sealed(row.sealed),
                saved_at: row.saved_at,
            },
        }
    }
}

fn workspace(scope: &TenantScope) -> Uuid {
    scope.workspace().uuid()
}

/// The accounts of every part, in the order they were saved. A row of a part with a name this build cannot read is
/// left alone.
pub(crate) async fn all(txn: &TenantTxn) -> Result<BTreeMap<PartId, Vec<MoreAccount>>, DbErr> {
    let rows = Entity::find()
        .filter(Column::WorkspaceId.eq(workspace(txn.scope())))
        .order_by_asc(Column::SavedAt)
        .order_by_asc(Column::AccountId)
        .all(txn.conn())
        .await?;
    let mut accounts: BTreeMap<PartId, Vec<MoreAccount>> = BTreeMap::new();
    for row in rows {
        let Ok(part) = PartId::parse(row.part.as_str()) else {
            continue;
        };
        accounts
            .entry(part)
            .or_default()
            .push(MoreAccount::from(row));
    }
    Ok(accounts)
}

/// One account of a part.
pub(crate) async fn one(
    txn: &TenantTxn,
    part: &PartId,
    id: Uuid,
) -> Result<Option<MoreAccount>, DbErr> {
    let key = (workspace(txn.scope()), part.to_string(), id);
    let row = Entity::find_by_id(key).one(txn.conn()).await?;
    Ok(row.map(MoreAccount::from))
}

/// Adds an account, or writes the label and the fields of the one with this id.
pub(crate) async fn save(
    txn: &TenantTxn,
    part: &PartId,
    id: Uuid,
    label: &str,
    sealed: Sealed,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let row = ActiveModel {
        workspace_id: ActiveValue::Set(workspace(txn.scope())),
        part: ActiveValue::Set(part.to_string()),
        account_id: ActiveValue::Set(id),
        label: ActiveValue::Set(label.to_owned()),
        sealed: ActiveValue::Set(sealed.0),
        saved_at: ActiveValue::Set(now),
    };
    let there_already = OnConflict::columns([Column::WorkspaceId, Column::Part, Column::AccountId])
        .update_columns([Column::Label, Column::Sealed, Column::SavedAt])
        .to_owned();
    Entity::insert(row)
        .on_conflict(there_already)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

/// Removes an account, saying whether there was one.
pub(crate) async fn remove(txn: &TenantTxn, part: &PartId, id: Uuid) -> Result<bool, DbErr> {
    let key = (workspace(txn.scope()), part.to_string(), id);
    let removed = Entity::delete_by_id(key).exec(txn.conn()).await?;
    Ok(removed.rows_affected > 0)
}

pub(crate) struct CreateAccounts;

impl MigrationName for CreateAccounts {
    fn name(&self) -> &'static str {
        "m0004_part_accounts"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateAccounts {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let accounts = Table::create()
            .table(Entity)
            .col(text(Column::Part))
            .col(uuid(Column::AccountId))
            .col(text(Column::Label))
            .col(binary(Column::Sealed))
            .col(timestamp_with_time_zone(Column::SavedAt))
            .primary_key(
                Index::create()
                    .col(Column::WorkspaceId)
                    .col(Column::Part)
                    .col(Column::AccountId),
            )
            .to_owned();
        create_workspace_table(manager, accounts).await
    }
}
