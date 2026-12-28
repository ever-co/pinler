// SPDX-License-Identifier: Apache-2.0
//! The migrator against a real server.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::time::Duration;

use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::name::{ModuleId, TableName};
use ever_pinler_core::secret::Secret;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_db::{
    Connections, DatabaseSettings, DbErr, MigrateError, MigrationSet, Migrator, NoPolicy,
    TableDecl, create_workspace_table,
};
use ever_pinler_test_utils::{OWNER_ROLE, RUNTIME_ROLE, TEST_NOW};
use sea_orm_migration::schema::pk_uuid;
use sea_orm_migration::sea_query::{Index, IndexCreateStatement, Table};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};
use sqlx::{AssertSqlSafe, Connection, Executor, PgConnection};

const NOTHING: [&str; 0] = [];

/// What a migration of these tests does.
#[derive(Clone, Copy)]
enum Step {
    Workspace(&'static str),
    Plain(&'static str),
    Index(&'static str),
    Fail,
}

struct One(&'static str, Step);

impl MigrationName for One {
    fn name(&self) -> &str {
        self.0
    }
}

fn by_workspace(table: &'static str) -> IndexCreateStatement {
    Index::create()
        .if_not_exists()
        .name(format!("{table}_by_workspace"))
        .table(table)
        .col("workspace_id")
        .col("id")
        .to_owned()
}

#[async_trait::async_trait]
impl MigrationTrait for One {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let table = |name: &'static str| Table::create().table(name).col(pk_uuid("id")).to_owned();
        match self.1 {
            Step::Workspace(name) => {
                create_workspace_table(manager, table(name)).await?;
                manager.create_index(by_workspace(name)).await
            }
            Step::Plain(name) => manager.create_table(table(name)).await,
            Step::Index(name) => {
                let index = by_workspace(name).concurrently().to_owned();
                manager.create_index(index).await
            }
            Step::Fail => {
                manager.create_table(table("pins_half")).await?;
                Err(DbErr::Migration("it broke half way".to_owned()))
            }
        }
    }

    fn use_transaction(&self) -> Option<bool> {
        matches!(self.1, Step::Index(_)).then_some(false)
    }
}

fn step(name: &'static str, step: Step) -> Box<dyn MigrationTrait> {
    Box::new(One(name, step))
}

const PINS: ModuleId = ModuleId::from_static("pins");

fn boards() -> TableDecl {
    TableDecl::workspace(TableName::from_static("pins_boards"))
}

fn first() -> Vec<Box<dyn MigrationTrait>> {
    vec![step("m0001_boards", Step::Workspace("pins_boards"))]
}

fn first_and_broken() -> Vec<Box<dyn MigrationTrait>> {
    let mut migrations = first();
    migrations.push(step("m0002_notes", Step::Fail));
    migrations
}

fn both() -> Vec<Box<dyn MigrationTrait>> {
    let mut migrations = first();
    migrations.push(step("m0002_notes", Step::Workspace("pins_notes")));
    migrations
}

fn notes() -> TableDecl {
    TableDecl::workspace(TableName::from_static("pins_notes"))
}

fn of_pins(migrations: fn() -> Vec<Box<dyn MigrationTrait>>) -> Migrator {
    Migrator::new([MigrationSet::of_module(
        &PINS,
        migrations,
        vec![boards(), notes()],
    )])
}

async fn up(database: &TestDatabase, migrator: &Migrator) -> Result<Vec<String>, MigrateError> {
    let clock = FixedClock::at(TEST_NOW);
    let applied = migrator.up(&database.settings(), &clock).await?;
    Ok(applied.into_iter().map(|one| one.migration).collect())
}

async fn admin(database: &TestDatabase) -> PgConnection {
    let connection = PgConnection::connect(&database.addresses().admin).await;
    connection.expect("the server answers")
}

async fn texts(connection: &mut PgConnection, question: &str) -> Vec<String> {
    sqlx::query_scalar(AssertSqlSafe(question.to_owned()))
        .fetch_all(connection)
        .await
        .expect("an answer")
}

#[tokio::test]
async fn the_host_comes_first_and_a_second_run_finds_nothing_to_do() {
    let migrator = of_pins(both);
    let database = TestDatabase::empty(migrator.clone()).await;
    let app = database.app().await;
    let before = migrator.status(&app).await.expect("a status");
    assert!(before.iter().all(|set| set.applied.is_empty()));

    let applied = up(&database, &migrator).await.expect("migrated");
    assert_eq!(applied, ["m0001_workspaces", "m0001_boards", "m0002_notes"]);
    assert_eq!(up(&database, &migrator).await.expect("again"), NOTHING);

    let status = migrator.status(&app).await.expect("a status");
    let owners: Vec<_> = status.iter().map(|set| set.owner.as_str()).collect();
    assert_eq!(owners, ["host core", "pins"]);
    assert!(status.iter().all(|set| set.pending.is_empty()));
    let problems = migrator.table_problems(&app).await.expect("an answer");
    assert!(problems.is_empty(), "{problems:?}");
    let tables = "SELECT tablename::text FROM pg_tables WHERE schemaname = 'public'";
    let outside = texts(&mut admin(&database).await, tables).await;
    assert!(outside.is_empty(), "tables outside the schema: {outside:?}");
}

#[tokio::test]
async fn a_run_that_stopped_half_way_goes_on_where_it_stopped() {
    let broken = of_pins(first_and_broken);
    let database = TestDatabase::empty(broken.clone()).await;
    let error = up(&database, &broken).await.expect_err("it broke");
    let expected = "the migration m0002_notes of pins failed: Migration Error: it broke half way";
    assert_eq!(error.to_string(), expected);

    let app = database.app().await;
    let status = broken.status(&app).await.expect("a status");
    assert_eq!(status[1].applied, ["m0001_boards"]);
    assert_eq!(status[1].pending, ["m0002_notes"]);
    let half = "SELECT tablename::text FROM pg_tables WHERE tablename = 'pins_half'";
    assert_eq!(texts(&mut admin(&database).await, half).await, NOTHING);

    let applied = up(&database, &of_pins(both))
        .await
        .expect("the repaired build");
    assert_eq!(applied, ["m0002_notes"]);
}

#[tokio::test]
async fn two_runs_at_the_same_time_do_the_work_once() {
    let migrator = of_pins(both);
    let database = TestDatabase::empty(migrator.clone()).await;
    let (one, other) = tokio::join!(up(&database, &migrator), up(&database, &migrator));
    let (one, other) = (one.expect("migrated"), other.expect("migrated"));
    assert_eq!(one.len() + other.len(), 3, "{one:?} and {other:?}");
    assert!(one.is_empty() || other.is_empty());
}

#[tokio::test]
async fn a_run_gives_up_when_another_one_does_not_end() {
    let migrator = of_pins(both).lock_wait(Duration::from_millis(300));
    let database = TestDatabase::empty(migrator.clone()).await;
    let mut other = PgConnection::connect(&database.addresses().owner)
        .await
        .expect("a connection");
    let key: i64 = 0x5049_4E4C_4552;
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(key)
        .execute(&mut other)
        .await
        .expect("the lock");
    let error = up(&database, &migrator)
        .await
        .expect_err("the other one runs");
    assert!(matches!(error, MigrateError::Busy), "{error}");
    other.close().await.expect("the other one ends");
    let applied = up(&database, &migrator.lock_wait(Duration::from_secs(30))).await;
    assert_eq!(applied.expect("now it works").len(), 3);
}

#[tokio::test]
async fn an_older_build_works_with_the_database_of_a_newer_one() {
    let database = TestDatabase::empty(of_pins(both)).await;
    up(&database, &of_pins(both)).await.expect("migrated");
    let older = of_pins(first);
    assert_eq!(up(&database, &older).await.expect("no error"), NOTHING);
    let status = older.status(&database.app().await).await;
    assert_eq!(status.expect("a status")[1].newer, ["m0002_notes"]);
}

#[tokio::test]
async fn the_tables_of_another_schema_stay_as_they_were() {
    let migrator = of_pins(both);
    let database = TestDatabase::empty(migrator.clone()).await;
    let mut admin = admin(&database).await;
    // The old app has tables of its own in the same database, one of them with a name the new one uses as well.
    admin
        .execute(
            "CREATE TABLE public.pins_boards (id int, tenant text); \
             INSERT INTO public.pins_boards VALUES (1, 'acme'); \
             CREATE TABLE public.projects (id int)",
        )
        .await
        .expect("the old tables");
    let question = "SELECT table_name || '.' || column_name || ' ' || data_type \
         FROM information_schema.columns WHERE table_schema = 'public' ORDER BY 1";
    let before = texts(&mut admin, question).await;
    up(&database, &migrator).await.expect("migrated");
    assert_eq!(texts(&mut admin, question).await, before);
    let rows = "SELECT tenant FROM public.pins_boards";
    assert_eq!(texts(&mut admin, rows).await, ["acme"]);
}

#[tokio::test]
async fn the_runtime_role_works_with_the_tables_and_cannot_change_them() {
    let migrator = of_pins(both);
    let database = TestDatabase::empty(migrator.clone()).await;
    up(&database, &of_pins(first)).await.expect("one table");
    up(&database, &migrator).await.expect("one more");
    let mut runtime = PgConnection::connect(&database.addresses().runtime)
        .await
        .expect("a connection");
    for table in ["pins_boards", "pins_notes", "host_workspaces"] {
        let delete = format!("DELETE FROM pinler.{table}");
        let allowed = runtime.execute(AssertSqlSafe(delete)).await;
        allowed.expect("the rights on a table");
    }
    let refused = [
        "CREATE TABLE pinler.more (id int)",
        "DROP TABLE pinler.pins_notes",
        "ALTER TABLE pinler.pins_notes DISABLE ROW LEVEL SECURITY",
        "DELETE FROM pinler.pins_migrations",
        "INSERT INTO pinler.host_core_migrations VALUES ('x', now())",
    ];
    for statement in refused {
        assert!(runtime.execute(statement).await.is_err(), "{statement}");
    }
}

#[tokio::test]
async fn a_row_of_a_frozen_table_never_changes() {
    let set = MigrationSet::of_module(&PINS, both, vec![boards().frozen(), notes()]);
    let migrator = Migrator::new([set]);
    let database = TestDatabase::empty(migrator.clone()).await;
    // Every run gives the rights on all tables again, so the second one has to take them back as well.
    for _ in 0..2 {
        up(&database, &migrator).await.expect("the tables");
        let mut runtime = PgConnection::connect(&database.addresses().runtime)
            .await
            .expect("a connection");
        for change in [
            "UPDATE pinler.pins_boards SET id = id",
            "UPDATE pinler.pins_boards SET workspace_id = workspace_id WHERE false",
            "DELETE FROM pinler.pins_boards",
            "TRUNCATE pinler.pins_boards",
            "SELECT 1 FROM pinler.pins_boards FOR SHARE",
        ] {
            let refusal = runtime.execute(change).await.expect_err(change);
            let refusal = refusal
                .as_database_error()
                .expect("an answer of the database");
            assert_eq!(refusal.code().as_deref(), Some("42501"), "{change}");
        }
        for allowed in [
            "SELECT count(*) FROM pinler.pins_boards",
            "INSERT INTO pinler.pins_boards SELECT * FROM pinler.pins_boards",
            "UPDATE pinler.pins_notes SET id = id",
        ] {
            runtime.execute(allowed).await.expect(allowed);
        }
    }
}

#[tokio::test]
async fn a_row_of_an_unchanging_table_goes_and_never_changes() {
    let set = MigrationSet::of_module(&PINS, both, vec![boards().unchanging(), notes()]);
    let migrator = Migrator::new([set]);
    let database = TestDatabase::empty(migrator.clone()).await;
    for _ in 0..2 {
        up(&database, &migrator).await.expect("the tables");
        let mut runtime = PgConnection::connect(&database.addresses().runtime)
            .await
            .expect("a connection");
        let change = "UPDATE pinler.pins_boards SET id = id";
        let refusal = runtime.execute(change).await.expect_err(change);
        let refusal = refusal
            .as_database_error()
            .expect("an answer of the database");
        assert_eq!(refusal.code().as_deref(), Some("42501"));
        for allowed in [
            "SELECT count(*) FROM pinler.pins_boards",
            "INSERT INTO pinler.pins_boards SELECT * FROM pinler.pins_boards",
            "DELETE FROM pinler.pins_boards",
        ] {
            runtime.execute(allowed).await.expect(allowed);
        }
    }
}

#[tokio::test]
async fn a_role_that_protects_nothing_is_refused() {
    let migrator = of_pins(both);
    let database = TestDatabase::empty(migrator.clone()).await;
    let clock = FixedClock::at(TEST_NOW);
    let with_role = |role: &str| {
        let runtime = &database.addresses().runtime;
        DatabaseSettings {
            runtime: Some(Secret::new(runtime.replace(RUNTIME_ROLE, role))),
            ..database.settings()
        }
    };
    for unbound in [OWNER_ROLE, "postgres"] {
        let error = migrator.up(&with_role(unbound), &clock).await;
        let error = error.expect_err("the policies do not bind it");
        assert!(matches!(error, MigrateError::UnboundRole(_)), "{error}");
    }
    let error = migrator.up(&with_role("nobody_of_this_name"), &clock).await;
    let error = error.expect_err("no such role");
    assert!(matches!(error, MigrateError::NoRole(_)), "{error}");
}

fn with_an_index() -> Vec<Box<dyn MigrationTrait>> {
    vec![
        step("m0001_boards", Step::Workspace("pins_boards")),
        step("m0002_index", Step::Index("pins_boards")),
    ]
}

#[tokio::test]
async fn a_migration_can_run_outside_a_transaction() {
    let set = MigrationSet::of_module(&PINS, with_an_index, vec![boards()]);
    let database = TestDatabase::migrated([set]).await;
    let status = database.migrator().status(&database.app().await).await;
    let status = status.expect("a status");
    assert_eq!(status[1].applied, ["m0001_boards", "m0002_index"]);
}

fn plain() -> Vec<Box<dyn MigrationTrait>> {
    vec![
        step("m0001_boards", Step::Plain("pins_boards")),
        step("m0002_seen", Step::Workspace("pins_seen")),
        step("m0003_lost", Step::Plain("pins_lost")),
    ]
}

/// The check of the tables, with every mistake it knows.
#[tokio::test]
async fn a_table_that_differs_from_its_declaration_is_named() {
    let seen = TableName::from_static("pins_seen");
    let tables = vec![
        boards(),
        TableDecl::listed(seen, NoPolicy::Installation, "Somebody thought so."),
        TableDecl::workspace(TableName::from_static("pins_gone")),
    ];
    let migrator = Migrator::new([MigrationSet::of_module(&PINS, plain, tables)]);
    let database = TestDatabase::empty(migrator.clone()).await;
    up(&database, &migrator).await.expect("migrated");
    let mut admin = admin(&database).await;
    admin
        .execute(
            "SET search_path = pinler; \
             ALTER TABLE pins_seen FORCE ROW LEVEL SECURITY; \
             ALTER TABLE pins_lost ADD board uuid REFERENCES pins_boards (id); \
             ALTER TABLE pins_boards ENABLE ROW LEVEL SECURITY; \
             CREATE POLICY reads ON pins_boards FOR SELECT USING (true); \
             CREATE VIEW pins_window AS SELECT * FROM pins_boards; \
             CREATE FUNCTION pins_now() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN RETURN NEW; END'; \
             CREATE TRIGGER pins_later AFTER INSERT ON pins_boards FOR EACH ROW EXECUTE FUNCTION pins_now()",
        )
        .await
        .expect("what nobody should do");
    let problems = migrator.table_problems(&database.app().await).await;
    let expected = [
        "pins_boards has no column workspace_id that is never empty",
        "pins_boards has no index that starts with workspace_id",
        "pins_boards has no row policy that binds every command",
        "nobody declares the table pins_lost",
        "pins_seen is listed as a table without a policy and has one",
        "nobody declares the table pins_window",
        "no migration makes the declared table pins_gone",
        "pins_lost has a reference to pins_boards, a table of another owner",
        "function pins_now: the code does such work, not the database",
        "trigger pins_later: the code does such work, not the database",
    ];
    assert_eq!(problems.expect("an answer"), expected);
}

#[tokio::test]
async fn sets_that_contradict_each_other_change_nothing() {
    let twice = [
        MigrationSet::of_module(&PINS, first, vec![boards()]),
        MigrationSet::of_host("pins", first, vec![boards()]),
    ];
    let migrator = Migrator::new(twice);
    let database = TestDatabase::empty(migrator.clone()).await;
    let error = up(&database, &migrator).await.expect_err("a contradiction");
    let text = error.to_string();
    assert!(
        text.contains("pins_boards does not start with host_"),
        "{text}"
    );
    assert!(
        text.contains("two owners make the table pins_boards"),
        "{text}"
    );
    let schemas = "SELECT nspname::text FROM pg_namespace WHERE nspname = 'pinler'";
    assert_eq!(texts(&mut admin(&database).await, schemas).await, NOTHING);
}

#[tokio::test]
async fn a_database_that_does_not_answer_is_an_error() {
    let migrator = of_pins(both);
    let settings = DatabaseSettings {
        owner: Secret::new("postgres://nobody:x@127.0.0.1:1/none"),
        runtime: None,
        pool: ever_pinler_db::PoolSettings::of(1),
    };
    let clock = FixedClock::at(TEST_NOW);
    assert!(migrator.up(&settings, &clock).await.is_err());
    assert!(Connections::open(&settings).await.is_err());
}
