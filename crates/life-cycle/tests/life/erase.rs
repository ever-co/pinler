// SPDX-License-Identifier: Apache-2.0
//! A workspace is gone with everything in it, or it is there as before.

use std::sync::Arc;

use ever_pinler_core::id::{IdGenerator as _, SystemIds, WorkspaceId};
use ever_pinler_db::testing::{ROLES, Role, TestDatabase};
use ever_pinler_module_api::WorkspaceOrder;
use ever_pinler_test_utils::two_workspaces;
use sea_orm::ConnectionTrait as _;
use sea_orm::sea_query::{Alias, Expr, Query};
use serde_json::{Value, json};
use time::Duration;
use uuid::Uuid;

use crate::support::{Build, Course, Server, Tables, add, authors, books, fill, shelves};

async fn started(role: Role) -> (TestDatabase, Server, Tables, Arc<Course>) {
    let course = Arc::new(Course::default());
    let database = TestDatabase::migrated([]).await;
    let modules = vec![books(&course), authors(&course), shelves(&course)];
    let server = Build::of(modules).start(&database, role).await;
    let server = server.expect("a server");
    let tables = fill(&database).await;
    (database, server, tables, course)
}

async fn orders(tables: &Tables) -> Vec<(bool, Value, Value)> {
    let orders = tables.all("host_workspace_orders").await.into_iter();
    let orders = orders.map(|order| {
        let is_done = !order["done_at"].is_null();
        (is_done, order["failed"].clone(), order["problem"].clone())
    });
    orders.collect()
}

#[tokio::test]
async fn nothing_of_an_erased_workspace_is_left_in_any_table() {
    for role in ROLES {
        let (_database, server, tables, course) = started(role).await;
        let [acme, birch] = two_workspaces();
        let of_birch = tables.rows_of(birch.id).await;

        server.order(WorkspaceOrder::Erase(acme.id)).await;
        assert!(
            tables.is_listed(acme.id).await,
            "an order waits for its turn"
        );
        server.finish_orders().await;

        assert!(!tables.is_listed(acme.id).await);
        let left = tables.rows_of(acme.id).await;
        assert!(left.values().all(Vec::is_empty), "as {role:?}: {left:?}");
        assert_eq!(tables.rows_of(birch.id).await, of_birch, "as {role:?}");
        assert!(tables.is_listed(birch.id).await);
        assert_eq!(
            course.steps(),
            ["shelves erase", "books erase", "authors erase"],
            "books needs authors, so it goes first"
        );
        assert_eq!(orders(&tables).await, [(true, Value::Null, Value::Null)]);
    }
}

#[tokio::test]
async fn the_record_of_the_installation_says_who_is_gone_and_nothing_about_them() {
    let (_database, server, tables, _) = started(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    server.order(WorkspaceOrder::Erase(acme.id)).await;
    server.finish_orders().await;
    server.finish_orders().await;

    let entries = tables.all("host_installation_audit").await;
    assert_eq!(entries.len(), 1, "once, however often the task runs");
    let order = &tables.all("host_workspace_orders").await[0]["id"];
    let entry = &entries[0];
    assert_eq!(entry["entry_type"], "host.workspace.erased");
    assert_eq!(entry["record"], json!(acme.id));
    assert_eq!(entry["actor"], "platform");
    assert_eq!(entry["details"], json!({ "order": order }));
}

#[tokio::test]
async fn an_order_about_a_workspace_that_is_gone_is_done() {
    let (_database, server, tables, _) = started(Role::Runtime).await;
    let [acme, birch] = two_workspaces();
    server.order(WorkspaceOrder::Erase(acme.id)).await;
    server.order(WorkspaceOrder::Erase(acme.id)).await;
    let (from, to) = (acme.id, birch.id);
    server.order(WorkspaceOrder::Move { from, to }).await;
    server.finish_orders().await;
    let done = (true, Value::Null, Value::Null);
    assert_eq!(orders(&tables).await, [done.clone(), done.clone(), done]);
    assert_eq!(tables.all("host_installation_audit").await.len(), 1);
}

#[tokio::test]
async fn a_failure_changes_nothing_and_is_tried_again_later() {
    let (_database, server, tables, course) = started(Role::Runtime).await;
    let [acme, birch] = two_workspaces();
    let before = tables.rows_of(acme.id).await;
    course.fail(Some("authors erase"));
    server.order(WorkspaceOrder::Erase(acme.id)).await;
    server.finish_orders().await;

    assert_eq!(
        tables.rows_of(acme.id).await,
        before,
        "books is there again"
    );
    let problem = json!("authors: the shelf is stuck");
    assert_eq!(orders(&tables).await, [(false, json!(1), problem.clone())]);
    course.steps();

    course.fail(None);
    let (from, to) = (birch.id, acme.id);
    server.order(WorkspaceOrder::Move { from, to }).await;
    server.finish_orders().await;
    assert_eq!(course.steps(), Vec::<String>::new(), "both wait");

    server.clock.advance(Duration::seconds(16));
    server.finish_orders().await;
    assert!(!tables.is_listed(acme.id).await);
    assert!(tables.is_listed(birch.id).await, "its target is gone");
    let gone = format!(
        "the workspace {}, which was to get everything, is gone",
        acme.id
    );
    let expected = [(true, json!(1), problem), (true, json!(1), json!(gone))];
    assert_eq!(orders(&tables).await, expected, "it is not tried again");

    server.order(WorkspaceOrder::Erase(birch.id)).await;
    server.finish_orders().await;
    assert!(
        !tables.is_listed(birch.id).await,
        "nothing waits for the move"
    );
}

/// A job of the workspace that a server works on now, with a hold until ten seconds from now.
async fn a_job_runs_in(tables: &Tables, workspace: WorkspaceId) -> Uuid {
    let id = SystemIds.next();
    let row = json!({
        "id": id,
        "module": "books",
        "kind": "measure",
        "workspace_id": workspace,
        "state": "running",
        "available_at": "2026-03-02T09:00:10Z",
        "turn": 1,
        "attempt": 1,
        "told": 0,
        "queued_at": "2026-03-01T09:00:00Z",
    });
    let txn = tables.txn().await;
    add(&txn, "host_jobs", &row).await.expect("a job");
    txn.commit().await.expect("kept");
    id
}

async fn the_job_ends(tables: &Tables, id: Uuid) {
    use sea_orm::sea_query::ExprTrait as _;

    let txn = tables.txn().await;
    let ended = Query::update()
        .table(Alias::new("host_jobs"))
        .value(Alias::new("state"), "ended")
        .and_where(Expr::col(Alias::new("id")).eq(id))
        .to_owned();
    txn.conn().execute(&ended).await.expect("ended");
    txn.commit().await.expect("kept");
}

#[tokio::test]
async fn an_erase_waits_for_a_job_that_runs_in_the_workspace() {
    let (_database, server, tables, _) = started(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let job = a_job_runs_in(&tables, acme.id).await;
    server.order(WorkspaceOrder::Erase(acme.id)).await;
    server.finish_orders().await;
    assert!(tables.is_listed(acme.id).await, "the job runs");
    let waits = format!(
        "a job of the workspace {} is running, the order waits for it",
        acme.id
    );
    assert_eq!(orders(&tables).await, [(false, json!(1), json!(waits))]);

    the_job_ends(&tables, job).await;
    server.clock.advance(Duration::seconds(16));
    server.finish_orders().await;
    assert!(!tables.is_listed(acme.id).await);
}

#[tokio::test]
async fn a_move_waits_for_a_job_that_runs_in_its_source() {
    let (_database, server, tables, _) = started(Role::Runtime).await;
    let [acme, birch] = two_workspaces();
    let job = a_job_runs_in(&tables, birch.id).await;
    let before = tables.rows_of(acme.id).await;
    let (from, to) = (birch.id, acme.id);
    server.order(WorkspaceOrder::Move { from, to }).await;
    server.finish_orders().await;
    assert!(tables.is_listed(birch.id).await, "the job runs");
    assert_eq!(tables.rows_of(acme.id).await, before, "nothing came over");
    let waits = format!(
        "a job of the workspace {} is running, the order waits for it",
        birch.id
    );
    assert_eq!(orders(&tables).await, [(false, json!(1), json!(waits))]);

    the_job_ends(&tables, job).await;
    server.clock.advance(Duration::seconds(16));
    server.finish_orders().await;
    assert!(!tables.is_listed(birch.id).await);
}

#[tokio::test]
async fn a_job_whose_hold_ran_out_does_not_hold_up_an_erase() {
    let (_database, server, tables, _) = started(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    a_job_runs_in(&tables, acme.id).await;
    server.clock.advance(Duration::seconds(11));
    server.order(WorkspaceOrder::Erase(acme.id)).await;
    server.finish_orders().await;
    assert!(
        !tables.is_listed(acme.id).await,
        "no server works on it any more"
    );
}

#[tokio::test]
async fn one_workspace_does_not_wait_for_the_trouble_of_another() {
    let (_database, server, tables, course) = started(Role::Runtime).await;
    let [acme, birch] = two_workspaces();
    server.order(WorkspaceOrder::Erase(acme.id)).await;
    course.fail(Some("authors erase"));
    server.finish_orders().await;
    course.fail(None);
    server.order(WorkspaceOrder::Erase(birch.id)).await;
    server.finish_orders().await;
    assert!(tables.is_listed(acme.id).await);
    assert!(!tables.is_listed(birch.id).await);
}

/// The server goes down while a module erases its rows. Nothing was kept, and the next server begins again.
#[tokio::test]
async fn the_next_server_finishes_what_the_last_one_began() {
    let (database, server, tables, course) = started(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    let before = tables.rows_of(acme.id).await;
    server.order(WorkspaceOrder::Erase(acme.id)).await;
    course.stick("authors erase");
    let life = Arc::clone(&server.life);
    let working = tokio::spawn(async move { life.finish_orders().await });
    course.reached.notified().await;
    working.abort();
    assert!(working.await.expect_err("it was cut off").is_cancelled());
    assert_eq!(tables.rows_of(acme.id).await, before);

    let course = Arc::new(Course::default());
    let modules = vec![authors(&course), books(&course), shelves(&course)];
    let next = Build::of(modules).start(&database, Role::Runtime).await;
    next.expect("a server").finish_orders().await;
    assert!(!tables.is_listed(acme.id).await);
    assert!(tables.rows_of(acme.id).await.values().all(Vec::is_empty));
}

/// Someone still writes in the workspace while it is erased. Their row is not left without a workspace.
#[tokio::test]
async fn a_row_that_comes_in_meanwhile_is_not_left_behind() {
    let (_database, server, tables, course) = started(Role::Runtime).await;
    let [acme, _] = two_workspaces();
    server.order(WorkspaceOrder::Erase(acme.id)).await;
    course.stick("authors erase");
    let life = Arc::clone(&server.life);
    let working = tokio::spawn(async move { life.finish_orders().await });
    course.reached.notified().await;
    let late = json!({ "id": acme.id, "workspace_id": acme.id, "text": "late" });
    let txn = tables.txn().await;
    let added = add(&txn, "books_notes", &late).await;
    added.expect("the workspace is still there");
    txn.commit().await.expect("a note");
    course.released.notify_one();
    let turn = working.await.expect("the turn ends");
    turn.expect("a turn");

    assert!(tables.is_listed(acme.id).await);
    let notes = tables.rows_of(acme.id).await.remove("books_notes");
    assert_eq!(notes.expect("the table").len(), 2, "the old one is back");
    let (is_done, failed, problem) = orders(&tables).await.remove(0);
    assert_eq!((is_done, failed), (false, json!(1)));
    let problem = problem.as_str().expect("a reason");
    assert!(problem.contains("books_notes"), "{problem}");

    server.clock.advance(Duration::seconds(16));
    course.released.notify_one();
    server.finish_orders().await;
    assert!(!tables.is_listed(acme.id).await);
    assert!(tables.rows_of(acme.id).await.values().all(Vec::is_empty));
}

#[tokio::test]
async fn two_servers_do_one_order_once() {
    let (database, server, tables, course) = started(Role::Runtime).await;
    let [acme, birch] = two_workspaces();
    let modules = vec![authors(&course), books(&course), shelves(&course)];
    let other = Build::of(modules).start(&database, Role::Runtime).await;
    let other = other.expect("a server");
    server.order(WorkspaceOrder::Erase(acme.id)).await;
    tokio::join!(server.finish_orders(), other.finish_orders());
    assert_eq!(course.steps().len(), 3);
    assert_eq!(orders(&tables).await, [(true, Value::Null, Value::Null)]);
    assert!(tables.is_listed(birch.id).await);
}
