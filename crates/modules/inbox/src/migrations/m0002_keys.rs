// SPDX-License-Identifier: Apache-2.0
//! The keys a workspace signs addresses with.

use ever_pinler_db::{DbErr, create_workspace_table};
use sea_orm::sea_query::{ConditionalStatement as _, Expr, ExprTrait as _, Index, Table};
use sea_orm_migration::schema::{blob, boolean, integer, timestamp_with_time_zone};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use super::limit;
use crate::tables::key;

pub(super) struct CreateKeys;

impl MigrationName for CreateKeys {
    fn name(&self) -> &'static str {
        "m0002_keys"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateKeys {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        use key::Column as C;
        let keys = Table::create()
            .table(key::Entity)
            .col(integer(C::Number))
            .col(blob(C::Sealed))
            .col(boolean(C::UsedForNew))
            .col(timestamp_with_time_zone(C::MadeAt))
            .primary_key(Index::create().col(C::WorkspaceId).col(C::Number))
            .check(limit("inbox_keys_number", "number BETWEEN 0 AND 65535"))
            .to_owned();
        create_workspace_table(manager, keys).await?;
        let one_for_new = Index::create()
            .name("inbox_keys_one_for_new")
            .table(key::Entity)
            .col(C::WorkspaceId)
            .and_where(Expr::col(C::UsedForNew).eq(true))
            .unique()
            .to_owned();
        manager.create_index(one_for_new).await
    }
}
