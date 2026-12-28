// SPDX-License-Identifier: Apache-2.0
//! What a supplier answered, held beside its run until the recommendation rules were asked. A row lives for seconds. It
//! is what the run completes with when the rules never come back, because the supplier has been paid.

use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, TableDecl, create_workspace_table};
use sea_orm::sea_query::{Index, Table};
use sea_orm_migration::schema::{json_binary, uuid};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

const HELD: TableName = TableName::from_static("research_held_results");

/// The answer for one run.
pub(crate) mod held {
    use sea_orm::entity::prelude::*;
    use serde::Serialize;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize)]
    #[sea_orm(table_name = "research_held_results")]
    pub(crate) struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) workspace_id: Uuid,
        /// The run.
        #[sea_orm(primary_key, auto_increment = false)]
        pub(crate) id: Uuid,
        /// The findings, recommendations and cost, as the supplier gave them.
        pub(crate) result: Json,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

pub(super) fn declared() -> TableDecl {
    TableDecl::workspace(HELD).entity(held::Entity)
}

pub(super) struct HoldResults;

impl MigrationName for HoldResults {
    fn name(&self) -> &'static str {
        "m0005_research_held_results"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for HoldResults {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        use held::Column as H;
        let table = Table::create()
            .table(held::Entity)
            .col(uuid(H::Id))
            .col(json_binary(H::Result))
            .primary_key(Index::create().col(H::WorkspaceId).col(H::Id))
            .to_owned();
        create_workspace_table(manager, table).await
    }
}
