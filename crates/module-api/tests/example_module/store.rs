// SPDX-License-Identifier: Apache-2.0
//! The table of the example module: its entity, its migration and its queries.

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_db::{DbErr, TenantTxn, Txn, create_workspace_table};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, Index, Table};
use sea_orm::{ActiveValue, QueryOrder, QuerySelect};
use sea_orm_migration::schema::{integer_null, pk_uuid, text, timestamp_with_time_zone};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};
use serde::Serialize;
use time::OffsetDateTime;

pub mod entry {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "words_entries")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: Uuid,
        pub workspace_id: Uuid,
        pub text: String,
        pub length: Option<i32>,
        #[serde(with = "time::serde::rfc3339")]
        pub created_at: OffsetDateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub use entry::Model as Entry;

pub async fn list(txn: &TenantTxn) -> Result<Vec<Entry>, DbErr> {
    entry::Entity::find()
        .filter(entry::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .order_by_asc(entry::Column::CreatedAt)
        .all(txn.conn())
        .await
}

/// One word of the workspace, by its id.
pub async fn one(txn: &TenantTxn, id: Uuid) -> Result<Option<Entry>, DbErr> {
    entry::Entity::find_by_id(id)
        .filter(entry::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .one(txn.conn())
        .await
}

pub async fn count(txn: &TenantTxn) -> Result<u64, DbErr> {
    entry::Entity::find()
        .filter(entry::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .count(txn.conn())
        .await
}

pub async fn add(
    txn: &TenantTxn,
    id: Uuid,
    text: &str,
    now: OffsetDateTime,
) -> Result<Entry, DbErr> {
    let entry = entry::ActiveModel {
        id: ActiveValue::Set(id),
        workspace_id: ActiveValue::Set(txn.scope().workspace().uuid()),
        text: ActiveValue::Set(text.to_owned()),
        length: ActiveValue::Set(None),
        created_at: ActiveValue::Set(now),
    };
    entry.insert(txn.conn()).await
}

pub async fn measure(txn: &TenantTxn, id: Uuid) -> Result<(), DbErr> {
    let found = entry::Entity::find_by_id(id)
        .filter(entry::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .one(txn.conn())
        .await?;
    let Some(found) = found else {
        return Ok(());
    };
    let length = i32::try_from(found.text.chars().count()).unwrap_or(i32::MAX);
    let mut found: entry::ActiveModel = found.into();
    found.length = ActiveValue::Set(Some(length));
    found.update(txn.conn()).await?;
    Ok(())
}

/// The words without a length, ordered by id, held until the transaction ends: each is written as it is, so whoever
/// measures one waits.
pub async fn hold_unmeasured(
    txn: &TenantTxn,
    after: Option<Uuid>,
    limit: u32,
) -> Result<Vec<Entry>, DbErr> {
    let mut waiting = entry::Entity::find()
        .select_only()
        .column(entry::Column::Id)
        .filter(entry::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(entry::Column::Length.is_null())
        .order_by_asc(entry::Column::Id)
        .limit(u64::from(limit));
    if let Some(after) = after {
        waiting = waiting.filter(entry::Column::Id.gt(after));
    }
    let ids: Vec<Uuid> = waiting.into_tuple().all(txn.conn()).await?;
    let mut held = entry::Entity::update_many()
        .col_expr(entry::Column::Text, Expr::col(entry::Column::Text))
        .filter(entry::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(entry::Column::Id.is_in(ids))
        .filter(entry::Column::Length.is_null())
        .exec_with_returning(txn.conn())
        .await?;
    held.sort_by_key(|entry| entry.id);
    Ok(held)
}

/// Gives a word another text.
pub async fn rename(txn: &TenantTxn, id: Uuid, text: &str) -> Result<(), DbErr> {
    entry::Entity::update_many()
        .col_expr(entry::Column::Text, Expr::value(text))
        .filter(entry::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(entry::Column::Id.eq(id))
        .exec(txn.conn())
        .await?;
    Ok(())
}

pub async fn all_of(txn: &Txn, workspace: WorkspaceId) -> Result<Vec<Entry>, DbErr> {
    entry::Entity::find()
        .filter(entry::Column::WorkspaceId.eq(workspace.uuid()))
        .all(txn.conn())
        .await
}

pub async fn erase(txn: &Txn, workspace: WorkspaceId) -> Result<(), DbErr> {
    entry::Entity::delete_many()
        .filter(entry::Column::WorkspaceId.eq(workspace.uuid()))
        .exec(txn.conn())
        .await?;
    Ok(())
}

pub async fn relocate(txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), DbErr> {
    entry::Entity::update_many()
        .col_expr(entry::Column::WorkspaceId, Expr::value(to.uuid()))
        .filter(entry::Column::WorkspaceId.eq(from.uuid()))
        .exec(txn.conn())
        .await?;
    Ok(())
}

pub fn migrations() -> Vec<Box<dyn MigrationTrait>> {
    vec![Box::new(CreateEntries)]
}

struct CreateEntries;

impl MigrationName for CreateEntries {
    fn name(&self) -> &'static str {
        "m0001_entries"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateEntries {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let entries = Table::create()
            .table(entry::Entity)
            .col(pk_uuid(entry::Column::Id))
            .col(text(entry::Column::Text))
            .col(integer_null(entry::Column::Length))
            .col(timestamp_with_time_zone(entry::Column::CreatedAt))
            .to_owned();
        create_workspace_table(manager, entries).await?;
        let by_workspace = Index::create()
            .name("words_entries_workspace")
            .table(entry::Entity)
            .col(entry::Column::WorkspaceId)
            .col(entry::Column::CreatedAt)
            .to_owned();
        manager.create_index(by_workspace).await
    }
}
