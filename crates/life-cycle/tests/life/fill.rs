// SPDX-License-Identifier: Apache-2.0
//! A demo workspace that a module asks to be filled again is filled by the runner of orders, or later when it failed.

use std::sync::Arc;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_db::testing::{Role, TestDatabase};
use ever_pinler_module_api::WorkspaceOrder;
use serde_json::{Value, json};
use time::Duration;

use crate::support::{Build, Course, Server, Tables, authors, books, demo_workspace, fill};

async fn started() -> (TestDatabase, Server, Tables, Arc<Course>) {
    let course = Arc::new(Course::default());
    let database = TestDatabase::migrated([]).await;
    let modules = vec![books(&course), authors(&course)];
    let build = Build {
        wanted: Some("books,authors"),
        ..Build::of(modules)
    };
    let server = build.start(&database, Role::Runtime).await;
    let server = server.expect("a server");
    let tables = fill(&database).await;
    (database, server, tables, course)
}

/// Whether each order is done, how often it failed, and why.
async fn orders(tables: &Tables) -> Vec<(bool, Value, Value)> {
    let orders = tables.all("host_workspace_orders").await.into_iter();
    let orders = orders.map(|order| {
        let is_done = !order["done_at"].is_null();
        (is_done, order["failed"].clone(), order["problem"].clone())
    });
    orders.collect()
}

/// How many rows each table holds for the workspace.
async fn counted(tables: &Tables, workspace: WorkspaceId) -> Vec<usize> {
    let contents = tables.rows_of(workspace).await;
    let notes = ["authors_notes", "books_notes"].map(|table| contents[table].len());
    notes.into()
}

fn filled(course: &Course) -> Vec<String> {
    let steps = course.steps().into_iter();
    steps.filter(|step| step.ends_with("demo")).collect()
}

#[tokio::test]
async fn a_fill_that_a_module_orders_is_done_by_the_runner() {
    let (_database, server, tables, course) = started().await;
    let demo = demo_workspace(&tables).await;
    server.order(WorkspaceOrder::FillDemo(demo.id)).await;
    server.order(WorkspaceOrder::FillDemo(demo.id)).await;
    assert_eq!(orders(&tables).await.len(), 1, "one waits already");
    assert_eq!(counted(&tables, demo.id).await, [0, 0]);

    server.finish_orders().await;
    assert_eq!(counted(&tables, demo.id).await, [1, 1]);
    assert_eq!(filled(&course), ["authors demo", "books demo"]);
    let done = (true, Value::Null, Value::Null);
    assert_eq!(orders(&tables).await, std::slice::from_ref(&done));
    let order = &tables.all("host_workspace_orders").await[0]["id"];
    let entries = tables.all("host_installation_audit").await;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["entry_type"], "host.workspace.filled");
    assert_eq!(entries[0]["record"], json!(demo.id));
    assert_eq!(entries[0]["details"], json!({ "order": order }));

    server.order(WorkspaceOrder::FillDemo(demo.id)).await;
    server.finish_orders().await;
    assert_eq!(
        counted(&tables, demo.id).await,
        [1, 1],
        "it is emptied before it is filled"
    );
    assert_eq!(orders(&tables).await, [done.clone(), done]);
}

#[tokio::test]
async fn a_fill_that_failed_leaves_the_demo_as_it_was_and_is_tried_again_later() {
    let (_database, server, tables, course) = started().await;
    let demo = demo_workspace(&tables).await;
    course.fail(Some("books demo"));
    server.order(WorkspaceOrder::FillDemo(demo.id)).await;
    server.finish_orders().await;
    assert_eq!(counted(&tables, demo.id).await, [0, 0], "nothing is kept");
    let problem = json!("books: the shelf is stuck");
    assert_eq!(orders(&tables).await, [(false, json!(1), problem.clone())]);
    course.steps();

    course.fail(None);
    server.order(WorkspaceOrder::FillDemo(demo.id)).await;
    server.finish_orders().await;
    assert_eq!(filled(&course), Vec::<String>::new(), "it waits its time");
    assert_eq!(orders(&tables).await.len(), 1, "it waits already");

    server.clock.advance(Duration::seconds(16));
    server.finish_orders().await;
    assert_eq!(counted(&tables, demo.id).await, [1, 1]);
    assert_eq!(orders(&tables).await, [(true, json!(1), problem)]);
}
