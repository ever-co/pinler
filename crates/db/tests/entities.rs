// SPDX-License-Identifier: Apache-2.0
//! The entity of a table and the table itself: every difference that breaks a statement is named, and nothing else.
#![expect(
    clippy::expect_used,
    unreachable_pub,
    reason = "a test stops where it fails, and nobody links to it"
)]

use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::name::{ModuleId, TableName};
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_db::{DbErr, MigrationSet, Migrator, TableDecl, create_workspace_table};
use ever_pinler_test_utils::TEST_NOW;
use sea_orm_migration::schema::{
    array, big_integer, boolean, json_binary, pk_uuid, text, text_null, timestamp_with_time_zone,
};
use sea_orm_migration::sea_query::{ColumnType, Index, Table};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};
use sqlx::{Connection, Executor, PgConnection};

mod board {
    use sea_orm::entity::prelude::*;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "pins_boards")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: Uuid,
        pub workspace_id: Uuid,
        pub title: String,
        pub note: Option<String>,
        pub position: i64,
        pub is_public: bool,
        pub tags: Vec<String>,
        pub look: Json,
        pub made_at: TimeDateTimeWithTimeZone,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

struct Boards;

impl MigrationName for Boards {
    fn name(&self) -> &'static str {
        "m0001_boards"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Boards {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        use board::Column;
        let boards = Table::create()
            .table(board::Entity)
            .col(pk_uuid(Column::Id))
            .col(text(Column::Title))
            .col(text_null(Column::Note))
            .col(big_integer(Column::Position))
            .col(boolean(Column::IsPublic))
            .col(array(Column::Tags, ColumnType::Text))
            .col(json_binary(Column::Look))
            .col(timestamp_with_time_zone(Column::MadeAt))
            .to_owned();
        create_workspace_table(manager, boards).await?;
        let by_workspace = Index::create()
            .name("pins_boards_by_workspace")
            .table(board::Entity)
            .col(Column::WorkspaceId)
            .to_owned();
        manager.create_index(by_workspace).await
    }
}

fn pins(table: &'static str) -> MigrationSet {
    let table = TableDecl::workspace(TableName::from_static(table)).entity(board::Entity);
    let module = ModuleId::from_static("pins");
    MigrationSet::of_module(&module, || vec![Box::new(Boards)], vec![table])
}

/// What the check says after somebody changed the table and not the entity.
async fn problems_after(change: &'static str) -> Vec<String> {
    let migrator = Migrator::new([pins("pins_boards")]);
    let database = TestDatabase::empty(migrator.clone()).await;
    let clock = FixedClock::at(TEST_NOW);
    let applied = migrator.up(&database.settings(), &clock).await;
    applied.expect("migrated");
    let admin = PgConnection::connect(&database.addresses().admin).await;
    let mut admin = admin.expect("the server answers");
    admin.execute(change).await.expect("changed");
    let problems = migrator.table_problems(&database.app().await).await;
    problems.expect("an answer")
}

#[tokio::test]
async fn every_difference_that_breaks_a_statement_is_named() {
    let problems = problems_after(
        "ALTER TABLE pinler.pins_boards DROP COLUMN look, \
         ALTER COLUMN note SET NOT NULL, \
         ALTER COLUMN title DROP NOT NULL, \
         ALTER COLUMN position TYPE integer, \
         ADD COLUMN color text NOT NULL",
    )
    .await;
    let expected = [
        "pins_boards.title can be empty, in its entity it cannot",
        "pins_boards.note cannot be empty, in its entity it can",
        "pins_boards.position is int4, its entity wants int8",
        "pins_boards has no column look, which its entity asks for",
        "pins_boards.color needs a value, and its entity does not know it",
    ];
    assert_eq!(problems, expected);
}

#[tokio::test]
async fn a_column_that_waits_for_its_removal_is_in_order() {
    let problems = problems_after(
        "ALTER TABLE pinler.pins_boards ADD COLUMN color text, \
         ADD COLUMN size integer NOT NULL DEFAULT 1",
    )
    .await;
    assert_eq!(problems.len(), 0, "{problems:?}");
}

#[test]
fn an_entity_at_the_wrong_table_is_named() {
    let problems = pins("pins_notes").problems();
    assert_eq!(
        problems,
        ["the entity of table pins_notes asks for pins_boards"]
    );
}
