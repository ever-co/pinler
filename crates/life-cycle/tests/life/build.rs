// SPDX-License-Identifier: Apache-2.0
//! Modules the operator left out, modules this build does not have, and tables nobody answers for.

use std::sync::Arc;

use ever_pinler_db::testing::{Role, TestDatabase};
use ever_pinler_life_cycle::host_plans;
use ever_pinler_module_api::WorkspaceOrder;
use ever_pinler_test_utils::two_workspaces;
use serde_json::json;

use crate::support::{
    Build, Collected, Course, Tables, authors, books, fill, later_shelves, shelves, vault,
};

#[tokio::test]
async fn a_module_the_operator_left_out_still_gives_up_its_data() {
    let course = Arc::new(Course::default());
    let database = TestDatabase::migrated([]).await;
    let modules = || vec![authors(&course), books(&course), shelves(&course)];
    let all = Build::of(modules()).start(&database, Role::Runtime).await;
    all.expect("a server");
    let tables = fill(&database).await;

    let build = Build {
        wanted: Some("authors"),
        ..Build::of(modules())
    };
    let server = build.start(&database, Role::Runtime).await;
    let server = server.expect("a server");
    let [acme, birch] = two_workspaces();
    let mut sink = Collected::default();
    let exported = server.life.export(acme.id, &mut sink).await;
    let exported = exported.expect("an export").expect("the workspace");
    assert_eq!(exported.missing, Vec::<String>::new());
    assert_eq!(sink.0["shelves_notes"].len(), 1);

    server.order(WorkspaceOrder::Erase(acme.id)).await;
    server.finish_orders().await;
    let left = tables.rows_of(acme.id).await;
    assert!(left.values().all(Vec::is_empty), "{left:?}");
    let steps = course.steps();
    assert_eq!(steps.len(), 3, "{steps:?}");
    assert_eq!(steps[2], "authors erase", "what runs goes last");
    assert!(tables.is_listed(birch.id).await);
}

/// A module that ran once keeps its tables when the operator leaves it out, so its later migrations still reach them.
#[tokio::test]
async fn a_later_migration_reaches_the_tables_of_a_module_the_operator_left_out() {
    let course = Arc::new(Course::default());
    let database = TestDatabase::migrated([]).await;
    let first = Build::of(vec![authors(&course), shelves(&course)]);
    first
        .start(&database, Role::Runtime)
        .await
        .expect("a server");

    let later = Build {
        wanted: Some("authors"),
        ..Build::of(vec![authors(&course), later_shelves(&course)])
    };
    later
        .start(&database, Role::Runtime)
        .await
        .expect("a server");
    let tables = Tables::of(&database).await;
    let applied = tables.all("shelves_migrations").await;
    let applied: Vec<_> = applied.iter().map(|row| row["name"].clone()).collect();
    assert_eq!(applied, [json!("m0001_notes"), json!("m0002_shelf")]);
}

#[tokio::test]
async fn a_module_that_never_ran_gets_no_tables_and_is_no_hindrance() {
    let course = Arc::new(Course::default());
    let database = TestDatabase::migrated([]).await;
    let build = Build {
        wanted: Some("authors"),
        ..Build::of(vec![authors(&course), shelves(&course)])
    };
    let server = build.start(&database, Role::Runtime).await;
    let server = server.expect("a server");
    let tables = fill(&database).await;
    let [acme, _] = two_workspaces();
    assert!(!tables.rows_of(acme.id).await.contains_key("shelves_notes"));
    server.order(WorkspaceOrder::Erase(acme.id)).await;
    server.finish_orders().await;
    assert!(!tables.is_listed(acme.id).await);
    assert_eq!(course.steps(), ["authors erase"]);
}

/// Nobody in this build knows what the tables of shelves hold, so a workspace would not be gone.
#[tokio::test]
async fn a_module_that_is_not_in_the_build_is_named_and_keeps_a_workspace_from_being_erased() {
    let course = Arc::new(Course::default());
    let database = TestDatabase::migrated([]).await;
    let before = vec![authors(&course), shelves(&course)];
    let before = Build::of(before).start(&database, Role::Runtime).await;
    let strangers = before.expect("a server").life.strangers().await;
    assert_eq!(strangers, Ok(Vec::new()));
    let tables = fill(&database).await;

    let server = Build::of(vec![authors(&course)]);
    let server = server.start(&database, Role::Runtime).await;
    let server = server.expect("a server");
    assert_eq!(
        server.life.strangers().await,
        Ok(vec!["shelves".to_owned()])
    );
    let [acme, birch] = two_workspaces();
    let (from, to) = (acme.id, birch.id);
    let rows = tables.rows_of(acme.id).await;
    for order in [
        WorkspaceOrder::Erase(acme.id),
        WorkspaceOrder::Move { from, to },
    ] {
        server.order(order).await;
        server.finish_orders().await;
    }
    assert_eq!(tables.rows_of(acme.id).await, rows);
    let orders = tables.all("host_workspace_orders").await;
    let problem = orders[0]["problem"].as_str().expect("a reason");
    assert!(problem.contains("tables of shelves"), "{problem}");
    assert_eq!(
        orders[1]["failed"],
        json!(null),
        "it waits for the first one"
    );

    let mut sink = Collected::default();
    let exported = server.life.export(acme.id, &mut sink).await;
    let exported = exported.expect("an export").expect("the workspace");
    assert_eq!(exported.missing, ["shelves"]);
    assert_eq!(sink.0["authors_notes"].len(), 1);
}

#[tokio::test]
async fn a_table_of_the_host_without_a_plan_keeps_the_server_from_starting() {
    let database = TestDatabase::migrated([]).await;
    let course = Arc::new(Course::default());
    let complete = Build::of(vec![authors(&course)]);
    assert!(complete.start(&database, Role::Owner).await.is_ok());

    for forgotten in 0..host_plans(vault()).len() {
        let mut plans = host_plans(vault());
        let tables = plans.remove(forgotten).tables();
        let build = Build {
            plans,
            ..Build::of(vec![authors(&course)])
        };
        let refused = build.start(&database, Role::Owner).await;
        let refused = refused.err().expect("a refusal");
        let problem = |name| format!("table {name} holds data of workspaces and no plan covers it");
        let expected: Vec<_> = tables.iter().map(problem).collect();
        assert_eq!(refused, expected);
    }
}
