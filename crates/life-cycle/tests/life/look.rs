// SPDX-License-Identifier: Apache-2.0
//! What an export holds, and what the public demo shows.

use std::sync::Arc;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_db::testing::{Role, TestDatabase};
use ever_pinler_test_utils::{CountedIds, two_workspaces};
use serde_json::{Value, json};

use crate::support::{
    Build, Collected, Contents, Course, authors, books, demo_workspace, fill, note_in, shelves,
};

#[tokio::test]
async fn an_export_holds_what_the_workspace_made_and_no_secret() {
    let course = Arc::new(Course::default());
    let database = TestDatabase::migrated([]).await;
    let modules = vec![books(&course), authors(&course)];
    let server = Build::of(modules).start(&database, Role::Runtime).await;
    let server = server.expect("a server");
    let tables = fill(&database).await;
    let [acme, birch] = two_workspaces();
    let mut sink = Collected::default();
    let exported = server.life.export(acme.id, &mut sink).await;
    let exported = exported.expect("an export").expect("the workspace");
    assert_eq!(exported.workspace, acme);
    assert_eq!(exported.missing, Vec::<String>::new());

    let written: Vec<_> = sink.0.keys().map(String::as_str).collect();
    let expected = [
        "authors_notes",
        "books_notes",
        "host_audit",
        "host_events",
        "host_part_accounts",
        "host_parts",
        "host_project_areas",
        "host_project_menus",
        "host_project_parts",
    ];
    assert_eq!(written, expected, "no job and no request key");
    let rows = tables.rows_of(acme.id).await;
    for (table, written) in &sink.0 {
        assert_eq!(written.len(), rows[table].len(), "{table}");
    }
    let text = json!(sink.0).to_string();
    assert!(!text.contains("sealed"), "{text}");
    assert!(!text.contains("birch"), "{text}");
    assert!(text.contains("account_saved_at"));
    assert!(
        text.contains("the second account of acme"),
        "an account beside the first leaves its name: {text}"
    );
    assert_eq!(
        tables.rows_of(acme.id).await,
        rows,
        "an export changes nothing"
    );

    let nobody = WorkspaceId(CountedIds::nth(1));
    let none = server.life.export(nobody, &mut Collected::default()).await;
    assert_eq!(none, Ok(None));
    assert!(tables.is_listed(birch.id).await);
}

/// The ids of the notes differ each time, and so do their seals.
fn texts(contents: &Contents) -> Vec<(&str, Vec<&Value>)> {
    let tables = contents.iter().filter(|(_, rows)| !rows.is_empty());
    let texts = tables.map(|(table, rows)| {
        let texts = rows.iter().map(|row| &row["text"]).collect();
        (table.as_str(), texts)
    });
    texts.collect()
}

#[tokio::test]
async fn the_demo_is_the_same_after_every_reset() {
    let course = Arc::new(Course::default());
    let database = TestDatabase::migrated([]).await;
    let modules = vec![books(&course), authors(&course), shelves(&course)];
    let build = Build {
        wanted: Some("books,authors"),
        ..Build::of(modules)
    };
    let server = build.start(&database, Role::Runtime).await;
    let server = server.expect("a server");
    let tables = fill(&database).await;
    let demo = demo_workspace(&tables).await;
    let note = json!("a demo note");
    let expected = vec![("authors_notes", vec![&note]), ("books_notes", vec![&note])];
    for _ in 0..2 {
        server.life.fill_demo(demo.id).await.expect("the demo");
        let contents = tables.rows_of(demo.id).await;
        assert_eq!(texts(&contents), expected);
        let sealed = &contents["books_notes"][0]["sealed"];
        assert_eq!(note_in(demo.id, sealed), "a demo secret");
    }
    let steps = course.steps();
    let filled: Vec<_> = steps.iter().filter(|step| step.ends_with("demo")).collect();
    let expected = ["authors demo", "books demo", "authors demo", "books demo"];
    assert_eq!(filled, expected);

    let [acme, _] = two_workspaces();
    let before = tables.rows_of(acme.id).await;
    let refused = server.life.fill_demo(acme.id).await;
    let refused = refused.expect_err("a workspace of people").to_string();
    assert_eq!(refused, "this is no demo workspace");
    assert_eq!(tables.rows_of(acme.id).await, before);
}
