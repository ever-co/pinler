// SPDX-License-Identifier: Apache-2.0
//! Connections, transactions and the schema they work in, against a real server.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::time::Duration;

use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_db::testing::{ROLES, TestDatabase};
use ever_pinler_db::{Connections, DatabaseSettings, Db, PoolSettings, TenantTxn, Txn, workspaces};
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::sea_query::{Alias, Expr, ExprTrait, Func, Query};
use sea_orm::{ConnectionTrait, FromQueryResult};
use sqlx::{Connection, PgConnection};

#[derive(Debug, FromQueryResult, PartialEq, Eq)]
struct Session {
    process: i32,
    schema: String,
    tenant: String,
}

/// Which connection of the pool this is, and what it remembers.
async fn session(txn: &Txn) -> Session {
    let setting =
        |name: &str| Func::cust("current_setting").args([Expr::val(name), Expr::val(true)]);
    let tenant = Func::coalesce([setting("pinler.tenant").into(), Expr::val("")]);
    let question = Query::select()
        .expr_as(Func::cust("pg_backend_pid"), Alias::new("process"))
        .expr_as(setting("search_path"), Alias::new("schema"))
        .expr_as(tenant, Alias::new("tenant"))
        .to_owned();
    let row = txn.conn().query_one(&question).await;
    let row = row.expect("an answer").expect("one row");
    Session::from_query_result(&row, "").expect("a session")
}

async fn app_with_one_connection(database: &TestDatabase) -> Db {
    let settings = DatabaseSettings {
        pool: PoolSettings::of(1),
        ..database.settings()
    };
    let connections = Connections::open(&settings).await;
    connections.expect("the database answers").app
}

#[tokio::test]
async fn every_new_connection_works_in_the_schema_also_after_a_broken_one() {
    let database = TestDatabase::migrated([]).await;
    let app = app_with_one_connection(&database).await;
    let before = session(&app.plain_txn().await.expect("a transaction")).await;
    assert_eq!(before.schema, "pinler");

    let admin = PgConnection::connect(&database.addresses().admin).await;
    sqlx::query("SELECT pg_terminate_backend($1, 5000)")
        .bind(before.process)
        .execute(&mut admin.expect("a connection"))
        .await
        .expect("the connection is cut");

    // The first use may still find the broken one.
    let mut again = app.plain_txn().await;
    if again.is_err() {
        again = app.plain_txn().await;
    }
    let after = session(&again.expect("a new connection")).await;
    assert_ne!(after.process, before.process);
    assert_eq!(after.schema, "pinler");
}

#[tokio::test]
async fn a_connection_forgets_the_workspace_of_a_transaction() {
    let database = TestDatabase::migrated([]).await;
    let app = app_with_one_connection(&database).await;
    let [acme, birch] = two_workspaces();
    let mut processes = Vec::new();
    for workspace in [acme.id, birch.id] {
        let scope = TenantScope::for_workspace(workspace);
        let txn = app.tenant_txn(&scope).await.expect("a transaction");
        let inside = session(&txn).await;
        assert_eq!(inside.tenant, workspace.to_string());
        txn.commit().await.expect("kept");
        let outside = session(&app.plain_txn().await.expect("a transaction")).await;
        assert_eq!(outside.tenant, "");
        processes.extend([inside.process, outside.process]);
    }
    processes.dedup();
    assert_eq!(processes.len(), 1, "one connection served all of them");
}

/// A pooler in front of the database keeps only so many prepared statements per connection. The driver must let go of
/// old ones and still get every answer right.
#[tokio::test]
async fn one_connection_takes_more_than_200_different_statements() {
    let database = TestDatabase::migrated([]).await;
    let app = app_with_one_connection(&database).await;
    let txn = app.plain_txn().await.expect("a transaction");
    for round in 0..2 {
        for number in 0..250_i32 {
            let question = Query::select()
                .expr_as(Expr::val(round).add(number), format!("answer_{number}"))
                .to_owned();
            let row = txn.conn().query_one(&question).await;
            let row = row.expect("an answer").expect("one row");
            let answer: i32 = row
                .try_get("", &format!("answer_{number}"))
                .expect("a number");
            assert_eq!(answer, round + number);
        }
    }
}

#[tokio::test]
async fn both_roles_read_and_write() {
    let database = TestDatabase::migrated([]).await;
    let [acme, birch] = two_workspaces();
    for role in ROLES {
        let app = database.app_as(role).await;
        let txn = app.plain_txn().await.expect("a transaction");
        let found = workspaces::by_name(&txn, &acme.name).await;
        assert_eq!(found.expect("a row"), Some(acme.clone()));
        let found = workspaces::by_id(&txn, birch.id).await;
        assert_eq!(found.expect("a row"), Some(birch.clone()));

        let mut twin = acme.clone();
        twin.id = ever_pinler_core::id::WorkspaceId(ever_pinler_test_utils::CountedIds::nth(9));
        let added = workspaces::add(&txn, &twin, TEST_NOW).await;
        assert!(!added.expect("an answer"), "the name is taken");
        twin.name = ever_pinler_core::name::WorkspaceName::from_static("cedar");
        let added = workspaces::add(&txn, &twin, TEST_NOW).await;
        assert!(added.expect("an answer"), "{role:?} adds one");
    }
}

#[tokio::test]
async fn a_request_waits_for_a_free_connection_only_so_long() {
    let database = TestDatabase::migrated([]).await;
    let wait = Duration::from_mins(1);
    let settings = DatabaseSettings {
        pool: PoolSettings {
            wait,
            ..PoolSettings::of(1)
        },
        ..database.settings()
    };
    let app = Connections::open(&settings).await.expect("connections").app;
    let busy = app.plain_txn().await.expect("a transaction");
    // The connection is open, however long that took. From here on only the wait passes, and it passes at once.
    tokio::time::pause();
    let asked = tokio::time::Instant::now();
    assert!(app.plain_txn().await.is_err(), "nothing is free");
    let waited = asked.elapsed();
    tokio::time::resume();
    assert!(waited >= wait && waited < 2 * wait, "{waited:?}");
    busy.rollback().await.expect("undone");
    app.ping().await.expect("free again");
}

#[tokio::test]
async fn one_role_for_everything_shares_its_connections() {
    let database = TestDatabase::migrated([]).await;
    let settings = DatabaseSettings {
        runtime: None,
        pool: PoolSettings::of(1),
        ..database.settings()
    };
    let connections = Connections::open(&settings).await.expect("connections");
    let txn = connections.app.plain_txn().await.expect("a transaction");
    let app = session(&txn).await;
    txn.commit().await.expect("kept");
    let owner = session(&connections.owner.txn().await.expect("a transaction")).await;
    assert_eq!(app, owner);
    connections.close().await.expect("closed");
}

#[tokio::test]
async fn a_nested_part_is_undone_alone() {
    let database = TestDatabase::migrated([]).await;
    let app = database.app().await;
    let [acme, _] = two_workspaces();
    let txn = app.plain_txn().await.expect("a transaction");
    let nested = txn.nested().await.expect("a part");
    let wrong = Query::select().column("nothing").from("nowhere").to_owned();
    assert!(nested.conn().query_one(&wrong).await.is_err());
    nested.rollback().await.expect("undone");
    let found = workspaces::by_id(&txn, acme.id).await;
    assert!(found.expect("the rest still works").is_some());
}

/// A transaction of something else, as a fake has it.
struct Elsewhere;

impl Transaction for Elsewhere {}

#[tokio::test]
async fn a_service_gets_the_transaction_of_its_caller_back() {
    let database = TestDatabase::migrated([]).await;
    let app = database.app().await;
    let [acme, _] = two_workspaces();
    let scope = TenantScope::for_workspace(acme.id);
    let tenant = app.tenant_txn(&scope).await.expect("a transaction");
    let of_tenant = TenantTxn::of_caller(&tenant).expect("the same transaction");
    assert_eq!(of_tenant.scope().workspace(), acme.id);
    let of_tenant = Txn::of_caller(&tenant).expect("the same transaction");
    assert_eq!(of_tenant.workspace(), Some(acme.id));
    assert_eq!(session(of_tenant).await, session(&tenant).await);

    let plain = app.plain_txn().await.expect("a transaction");
    let of_plain = Txn::of_caller(&plain).expect("the same transaction");
    assert_eq!(of_plain.workspace(), None);
    assert!(TenantTxn::of_caller(&plain).is_err(), "no workspace");
    assert!(Txn::of_caller(&Elsewhere).is_err(), "not of a database");
}
