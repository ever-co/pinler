// SPDX-License-Identifier: Apache-2.0
//! The isolation probe: right code passes, and every mistake it is there for is caught.
#![expect(
    clippy::expect_used,
    unreachable_pub,
    reason = "a test stops where it fails, and nobody links to it"
)]

use ever_pinler_core::id::{IdGenerator, SystemIds};
use ever_pinler_core::name::{ModuleId, TableName};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Leak, Probe, Role, TestDatabase};
use ever_pinler_db::{DbErr, MigrationSet, TableDecl, TenantTxn, create_workspace_table};
use ever_pinler_test_utils::two_workspaces;
use sea_orm::entity::prelude::*;
use sea_orm::{ActiveValue, QueryOrder};
use sea_orm_migration::schema::{pk_uuid, text, uuid};
use sea_orm_migration::sea_query::{ForeignKey, Index, Table};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};
use sqlx::{AssertSqlSafe, Connection, Executor, PgConnection};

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
    }

    impl ActiveModelBehavior for ActiveModel {}
}

mod note {
    use sea_orm::entity::prelude::*;

    #[sea_orm::model]
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "pins_notes")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: Uuid,
        pub workspace_id: Uuid,
        pub board_id: Uuid,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

struct Tables;

impl MigrationName for Tables {
    fn name(&self) -> &'static str {
        "m0001_tables"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for Tables {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let boards = Table::create()
            .table(board::Entity)
            .col(pk_uuid(board::Column::Id))
            .col(text(board::Column::Title))
            .to_owned();
        create_workspace_table(manager, boards).await?;
        let mut of_board = ForeignKey::create()
            .name("pins_notes_board")
            .from(note::Entity, note::Column::BoardId)
            .to(board::Entity, board::Column::Id)
            .to_owned();
        let notes = Table::create()
            .table(note::Entity)
            .col(pk_uuid(note::Column::Id))
            .col(uuid(note::Column::BoardId))
            .foreign_key(&mut of_board)
            .to_owned();
        create_workspace_table(manager, notes).await?;
        for table in ["pins_boards", "pins_notes"] {
            let index = Index::create()
                .name(format!("{table}_by_workspace"))
                .table(table)
                .col("workspace_id")
                .to_owned();
            manager.create_index(index).await?;
        }
        Ok(())
    }
}

async fn database() -> TestDatabase {
    let tables = ["pins_boards", "pins_notes"];
    let tables = tables.map(|name| TableDecl::workspace(TableName::from_static(name)));
    let pins = ModuleId::from_static("pins");
    let set = MigrationSet::of_module(&pins, || vec![Box::new(Tables)], tables.to_vec());
    TestDatabase::migrated([set]).await
}

async fn fill(txn: &TenantTxn) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let board = board::ActiveModel {
        id: ActiveValue::Set(SystemIds.next()),
        workspace_id: ActiveValue::Set(workspace),
        title: ActiveValue::Set("Plans".to_owned()),
    };
    let board = board.insert(txn.conn()).await?;
    let note = note::ActiveModel {
        id: ActiveValue::Set(SystemIds.next()),
        workspace_id: ActiveValue::Set(workspace),
        board_id: ActiveValue::Set(board.id),
    };
    note.insert(txn.conn()).await.map(drop)
}

async fn boards(txn: &TenantTxn) -> Result<Vec<board::Model>, DbErr> {
    board::Entity::find()
        .filter(board::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .order_by_asc(board::Column::Id)
        .all(txn.conn())
        .await
}

async fn rename(txn: &TenantTxn) -> Result<(), DbErr> {
    board::Entity::update_many()
        .col_expr(board::Column::Title, Expr::value("Other plans"))
        .filter(board::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .exec(txn.conn())
        .await
        .map(drop)
}

#[tokio::test]
async fn code_that_filters_passes() {
    let database = database().await;
    let probe = Probe::start(&database, fill).await.expect("two workspaces");
    probe.read("the boards", boards).await.expect("no leak");
    probe.write("rename", rename).await.expect("no leak");
}

#[tokio::test]
async fn a_read_without_a_filter_is_caught_as_the_owner() {
    let database = database().await;
    let probe = Probe::start(&database, fill).await.expect("two workspaces");
    let count = async |txn: &TenantTxn| board::Entity::find().count(txn.conn()).await;
    let leak = probe.read("the number of boards", count).await;
    let leak = leak.expect_err("it counts the boards of both");
    assert!(
        matches!(
            &leak,
            Leak::Read {
                role: Role::Owner,
                ..
            }
        ),
        "{leak}"
    );
}

#[tokio::test]
async fn a_write_without_a_filter_is_caught_as_the_owner() {
    let database = database().await;
    let probe = Probe::start(&database, fill).await.expect("two workspaces");
    let erase = async |txn: &TenantTxn| note::Entity::delete_many().exec(txn.conn()).await;
    let leak = probe.write("erase the notes", erase).await;
    let leak = leak.expect_err("it erases the notes of both");
    let Leak::Write { role, table, .. } = &leak else {
        unreachable!("{leak}");
    };
    assert_eq!((*role, table.as_str()), (Role::Owner, "pins_notes"));
}

/// The policy hides the rows of the other workspace here, so only the statement shows the mistake.
#[tokio::test]
async fn a_statement_that_leaves_the_workspace_to_the_policy_is_read() {
    let database = database().await;
    let (app, statements) = database.app_naming_workspaces().await;
    let [acme, _] = two_workspaces();
    let txn = app.tenant_txn(&TenantScope::for_workspace(acme.id)).await;
    let txn = txn.expect("a transaction");
    fill(&txn).await.expect("a board and a note");
    let found = boards(&txn).await.expect("the boards").len();
    rename(&txn).await.expect("other names");
    assert!(statements.left_out().is_empty(), "they name it");

    let counted = board::Entity::find().count(txn.conn()).await;
    assert_eq!(counted.expect("a count"), u64::try_from(found).unwrap_or(0));
    let left_out = statements.left_out();
    assert!(
        matches!(&left_out[..], [one] if one.contains("pins_boards")),
        "{left_out:?}"
    );
}

#[tokio::test]
#[should_panic(expected = "these statements leave the workspace to the row policy")]
async fn a_test_ends_red_when_nobody_looked_at_such_a_statement() {
    let database = database().await;
    let (app, _statements) = database.app_naming_workspaces().await;
    let [acme, _] = two_workspaces();
    let txn = app.tenant_txn(&TenantScope::for_workspace(acme.id)).await;
    let txn = txn.expect("a transaction");
    let counted = note::Entity::find().count(txn.conn()).await;
    counted.expect("a count");
}

/// The mistake of a route that takes an id from the caller and looks no further.
#[tokio::test]
async fn an_id_of_the_other_workspace_is_caught_as_the_owner() {
    let database = database().await;
    let probe = Probe::start(&database, fill).await.expect("two workspaces");
    let table = TableName::from_static("pins_notes");
    let ids = probe.ids_of_the_other(&table).await.expect("their notes");
    let one = async |txn: &TenantTxn| note::Entity::find_by_id(ids[0]).one(txn.conn()).await;
    let leak = probe.read("one note", one).await.expect_err("not its own");
    assert!(
        matches!(
            &leak,
            Leak::Read {
                role: Role::Owner,
                ..
            }
        ),
        "{leak}"
    );
}

#[tokio::test]
async fn a_table_the_test_forgot_is_named() {
    let database = database().await;
    let only_boards = async |txn: &TenantTxn| {
        let board = board::ActiveModel {
            id: ActiveValue::Set(SystemIds.next()),
            workspace_id: ActiveValue::Set(txn.scope().workspace().uuid()),
            title: ActiveValue::Set("Plans".to_owned()),
        };
        board.insert(txn.conn()).await.map(drop)
    };
    let leak = Probe::start(&database, only_boards).await;
    let leak = leak.expect_err("no note was made").to_string();
    assert_eq!(leak, "the test puts no row of acme into pins_notes");
}

/// Changes the policy of a table behind the back of the code and starts the probe.
async fn start_with(policy: &str) -> Leak {
    let database = database().await;
    let admin = PgConnection::connect(&database.addresses().admin).await;
    let mut admin = admin.expect("a connection");
    let change = format!("SET search_path = pinler; {policy}");
    let changed = admin.execute(AssertSqlSafe(change)).await;
    changed.expect("another policy");
    let leak = Probe::start(&database, fill).await;
    leak.expect_err("the policy is wrong")
}

#[tokio::test]
async fn a_table_without_a_policy_is_caught() {
    let leak = start_with("ALTER TABLE pins_notes DISABLE ROW LEVEL SECURITY").await;
    let expected = "the row policy of pins_notes shows the rows of another workspace";
    assert_eq!(leak.to_string(), expected);
}

#[tokio::test]
async fn a_policy_that_checks_only_reads_is_caught() {
    let leak = start_with("ALTER POLICY workspace ON pins_boards WITH CHECK (true)").await;
    let expected = "the row policy of pins_boards lets a row be given to another workspace";
    assert_eq!(leak.to_string(), expected);
}

/// A row that cannot move for another reason says nothing about the policy.
#[tokio::test]
async fn a_unique_index_does_not_hide_such_a_policy() {
    let leak = start_with(
        "ALTER POLICY workspace ON pins_boards WITH CHECK (true); \
         CREATE UNIQUE INDEX one_board ON pins_boards (workspace_id)",
    )
    .await;
    let expected = "the row policy of pins_boards lets a row be given to another workspace";
    assert_eq!(leak.to_string(), expected);
}

#[tokio::test]
async fn a_policy_that_shows_everything_without_a_workspace_is_caught() {
    let leak = start_with(
        "DROP POLICY workspace ON pins_boards; CREATE POLICY workspace ON pins_boards USING \
         (coalesce(current_setting('pinler.tenant', true), '') IN ('', workspace_id::text))",
    )
    .await;
    let expected =
        "the row policy of pins_boards shows rows to a transaction that names no workspace";
    assert_eq!(leak.to_string(), expected);
}
