// SPDX-License-Identifier: Apache-2.0
//! Everything a workspace has goes into another one, and what both have is kept once.

use std::collections::BTreeSet;
use std::sync::Arc;

use ever_pinler_core::id::{SystemIds, WorkspaceId};
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_db::Db;
use ever_pinler_db::testing::{ROLES, Role, TestDatabase};
use ever_pinler_jobs::{HOST, JobTable, Worker, WorkerSettings};
use ever_pinler_life_cycle::orders_task;
use ever_pinler_module_api::WorkspaceOrder;
use ever_pinler_test_utils::two_workspaces;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::support::{
    Build, Contents, Course, PROJECT_OF_BOTH, Server, Tables, account_in, add, authors, books,
    choices, fill, listed, note_in, project_of,
};

/// A server after everything of Acme was moved to Birch.
struct Moved {
    tables: Tables,
    /// What Birch has then.
    contents: Contents,
    /// It goes away with the last one who holds it.
    _database: TestDatabase,
}

async fn moved(role: Role, before: impl AsyncFnOnce(&Tables)) -> Moved {
    let course = Arc::new(Course::default());
    let database = TestDatabase::migrated([]).await;
    let modules = vec![books(&course), authors(&course)];
    let server = Build::of(modules).start(&database, role).await;
    let server = server.expect("a server");
    let tables = fill(&database).await;
    before(&tables).await;
    let [acme, birch] = two_workspaces();
    let (from, to) = (acme.id, birch.id);
    server.order(WorkspaceOrder::Move { from, to }).await;
    server.finish_orders().await;
    assert_eq!(course.steps(), ["authors move", "books move"]);
    Moved {
        contents: tables.rows_of(to).await,
        tables,
        _database: database,
    }
}

fn values(rows: &[Value], name: &str) -> BTreeSet<String> {
    let values = rows.iter().map(|row| row[name].as_str());
    values
        .map(|value| value.expect("a text").to_owned())
        .collect()
}

fn texts<const N: usize>(texts: [&str; N]) -> BTreeSet<String> {
    texts.map(str::to_owned).into()
}

/// Whose event it was, and its number in the list of events that leave.
fn number_of(event: &Value) -> Option<(&str, i64)> {
    Some((event["data"]["from"].as_str()?, event["place"].as_i64()?))
}

#[tokio::test]
async fn the_target_has_everything_and_the_source_is_gone() {
    for role in ROLES {
        let moved = moved(role, async |_| ()).await;
        let (tables, contents) = (&moved.tables, &moved.contents);
        let [acme, birch] = two_workspaces();
        assert!(!tables.is_listed(acme.id).await);
        assert!(tables.is_listed(birch.id).await);
        let left = tables.rows_of(acme.id).await;
        assert!(left.values().all(Vec::is_empty), "as {role:?}: {left:?}");

        for table in ["authors_notes", "books_notes"] {
            let notes = &contents[table];
            assert_eq!(values(notes, "text"), texts(["acme", "birch"]));
            for note in notes {
                let from = note["text"].as_str().expect("a text");
                let secret = format!("the secret of {from}");
                assert_eq!(note_in(birch.id, &note["sealed"]), secret, "as {role:?}");
            }
        }
        assert_eq!(contents["host_audit"].len(), 2);
        // An event that came along waits for a number behind those that somebody read in the target already.
        let events = &contents["host_events"];
        let mut numbers: Vec<(&str, i64)> = events.iter().filter_map(number_of).collect();
        numbers.sort_unstable();
        assert_eq!(numbers, [("acme", 0), ("birch", 3)]);
        let ends = &contents["host_event_ends"];
        assert_eq!(ends.len(), 1);
        assert_eq!(ends[0]["last"], 3);

        let entries = tables.all("host_installation_audit").await;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0]["entry_type"], "host.workspace.moved");
        assert_eq!(entries[0]["record"], json!(acme.id));
        assert_eq!(entries[0]["details"]["to"], json!(birch.id));
    }
}

#[tokio::test]
async fn what_the_target_chose_stays_and_an_account_opens_there() {
    let contents = moved(Role::Runtime, async |_| ()).await.contents;
    let [_, birch] = two_workspaces();
    let parts = &contents["host_parts"];
    assert_eq!(values(parts, "part"), texts(["books", "example.search"]));
    let part = |name: &str| {
        let found = parts.iter().find(|part| part["part"] == name);
        found.expect("the part")
    };
    let own = part("books");
    assert_eq!(own["settings"], json!({ "from": "birch" }));
    let account = account_in(birch.id, &own["sealed_account"]);
    assert_eq!(account, "the account of birch");
    let new = part("example.search");
    let account = account_in(birch.id, &new["sealed_account"]);
    assert_eq!(account, "the account of acme");
}

#[tokio::test]
async fn a_second_account_moves_with_its_id_and_opens_in_the_target() {
    let [acme, birch] = two_workspaces();
    let course = Arc::new(Course::default());
    let database = TestDatabase::migrated([]).await;
    let server = Build::of(vec![books(&course), authors(&course)]);
    let server = server.start(&database, Role::Runtime).await;
    let server = server.expect("a server");
    let tables = fill(&database).await;
    let before = tables.rows_of(acme.id).await;
    let id_of_acme = before["host_part_accounts"][0]["account_id"].clone();
    server
        .order(WorkspaceOrder::Move {
            from: acme.id,
            to: birch.id,
        })
        .await;
    server.finish_orders().await;

    let accounts = &tables.rows_of(birch.id).await["host_part_accounts"];
    assert_eq!(
        values(accounts, "label"),
        texts(["the second account of acme", "the second account of birch"])
    );
    for account in accounts {
        let label = account["label"].as_str().expect("a label");
        assert_eq!(account_in(birch.id, &account["sealed"]), label);
    }
    let moved = accounts
        .iter()
        .find(|account| account["account_id"] == id_of_acme);
    assert!(moved.is_some(), "the id stays: {accounts:?}");
}

/// What a workspace chose for a project: its answers, whether Press is in the menu, and whether books are on.
fn chosen_for(contents: &Contents, project: Uuid) -> Vec<Value> {
    let tables = [
        ("host_project_menus", "answers"),
        ("host_project_areas", "in_menu"),
        ("host_project_parts", "is_on"),
    ];
    let chosen = tables.iter().flat_map(|(table, column)| {
        let rows = contents[*table].iter();
        let of_project = rows.filter(|row| row["project_id"] == json!(project));
        of_project.map(|row| row[*column].clone())
    });
    chosen.collect()
}

#[tokio::test]
async fn what_was_chosen_for_a_project_goes_along_and_the_target_keeps_its_own() {
    for role in ROLES {
        let contents = moved(role, async |_| ()).await.contents;
        let [acme, birch] = two_workspaces();
        let of_acme = [json!(["acme"]), json!(true), json!(true)];
        let of_birch = [json!(["birch"]), json!(false), json!(false)];
        assert_eq!(chosen_for(&contents, project_of(&acme)), of_acme);
        assert_eq!(chosen_for(&contents, project_of(&birch)), of_birch);
        assert_eq!(chosen_for(&contents, PROJECT_OF_BOTH), of_birch);
    }
}

#[tokio::test]
async fn an_anonymous_workspace_takes_its_menu_into_an_account() {
    let database = TestDatabase::migrated([]).await;
    let modules = vec![books(&Arc::default()), authors(&Arc::default())];
    let server = Build::of(modules).start(&database, Role::Runtime).await;
    let server = server.expect("a server");
    let tables = fill(&database).await;
    let visitor = listed(&tables, "visitor-7", WorkspaceKind::Visitor).await;
    let project = project_of(&visitor);
    let txn = tables.txn().await;
    for (table, row) in choices(&visitor, project) {
        add(&txn, &table, &row).await.expect("a row");
    }
    txn.commit().await.expect("the rows");
    let before = chosen_for(&tables.rows_of(visitor.id).await, project);
    assert_eq!(before.len(), 3);

    let [_, birch] = two_workspaces();
    let (from, to) = (visitor.id, birch.id);
    server.order(WorkspaceOrder::Move { from, to }).await;
    server.finish_orders().await;

    assert_eq!(chosen_for(&tables.rows_of(birch.id).await, project), before);
    let left = tables.rows_of(visitor.id).await;
    assert!(left.values().all(Vec::is_empty), "{left:?}");
}

#[tokio::test]
async fn the_target_gets_what_it_did_not_choose_itself() {
    let only_off = async |tables: &Tables| {
        let [_, birch] = two_workspaces();
        let row = json!({
            "workspace_id": birch.id,
            "part": "example.search",
            "is_on": false,
            "settings": {},
            "changed_at": "2026-03-01T09:00:00Z",
        });
        let txn = tables.txn().await;
        add(&txn, "host_parts", &row).await.expect("a row");
        txn.commit().await.expect("a row");
    };
    let contents = moved(Role::Runtime, only_off).await.contents;
    let [_, birch] = two_workspaces();
    let mut parts = contents["host_parts"].iter();
    let search = parts.find(|part| part["part"] == "example.search");
    let search = search.expect("the part");
    assert_eq!(search["is_on"], false);
    let account = account_in(birch.id, &search["sealed_account"]);
    assert_eq!(account, "the account of acme");
    assert!(search["account_saved_at"].is_string());
}

/// An account that was sealed with a key the operator no longer has is no reason to lose the rest.
#[tokio::test]
async fn an_account_that_does_not_open_moves_as_it_is() {
    let broken = async |tables: &Tables| {
        let [acme, _] = two_workspaces();
        let row = json!({
            "workspace_id": acme.id,
            "part": "example.old",
            "settings": {},
            "sealed_account": "\\x0102",
            "account_saved_at": "2026-03-01T09:00:00Z",
            "changed_at": "2026-03-01T09:00:00Z",
        });
        let txn = tables.txn().await;
        add(&txn, "host_parts", &row).await.expect("a row");
        txn.commit().await.expect("a row");
    };
    let contents = moved(Role::Runtime, broken).await.contents;
    let mut parts = contents["host_parts"].iter();
    let old = parts.find(|part| part["part"] == "example.old");
    assert_eq!(old.expect("the part")["sealed_account"], "\\x0102");
}

#[tokio::test]
async fn what_waits_in_both_waits_once() {
    let contents = moved(Role::Runtime, async |_| ()).await.contents;
    let [_, birch] = two_workspaces();
    let key = |of: WorkspaceId, key: &str| format!("books/measure/{of}/{key}");
    let waiting = values(&contents["host_jobs"], "only_one");
    let expected = ["both", "acme", "birch"].map(|one| key(birch.id, one));
    assert_eq!(waiting, BTreeSet::from(expected));

    let keys = &contents["host_request_keys"];
    assert_eq!(values(keys, "key"), texts(["both", "acme", "birch"]));
    let both = keys.iter().find(|row| row["key"] == "both");
    assert_eq!(
        both.expect("the key")["answer"],
        "birch",
        "it keeps its own"
    );
}

#[tokio::test]
async fn a_move_to_itself_changes_nothing() {
    let course = Arc::new(Course::default());
    let database = TestDatabase::migrated([]).await;
    let server = Build::of(vec![authors(&course)]);
    let server = server.start(&database, Role::Runtime).await;
    let server = server.expect("a server");
    let tables = fill(&database).await;
    let [acme, _] = two_workspaces();
    let before = tables.rows_of(acme.id).await;
    let (from, to) = (acme.id, acme.id);
    server.order(WorkspaceOrder::Move { from, to }).await;
    server.finish_orders().await;
    assert_eq!(tables.rows_of(acme.id).await, before);
    assert!(tables.is_listed(acme.id).await);
    assert!(!tables.all("host_workspace_orders").await[0]["done_at"].is_null());
}

/// The worker of a server, with the task that carries orders out.
fn worker(server: &Server, db: &Db) -> Worker {
    let queue = JobTable::new(db.clone(), server.clock.clone(), Arc::new(SystemIds));
    let switches = Arc::clone(&server.host);
    let worker = Worker::new(queue, switches, WorkerSettings::default());
    let orders = orders_task(Arc::clone(&server.life));
    worker.with(&HOST, &(), Vec::new(), vec![orders])
}

#[tokio::test]
async fn a_move_is_carried_out_at_once_and_does_not_wait_for_the_clock() {
    let database = TestDatabase::migrated([]).await;
    let modules = vec![books(&Arc::default()), authors(&Arc::default())];
    let server = Build::of(modules).start(&database, Role::Runtime).await;
    let server = server.expect("a server");
    let tables = fill(&database).await;
    let db = database.app_as(Role::Runtime).await;
    let worker = worker(&server, &db);
    let turn = async || worker.run_due_tasks_by_name().await.expect("a turn");
    let carried_out = |ran: Vec<String>| {
        ran.iter()
            .any(|name| name == "host/finish-workspace-orders")
    };
    assert!(carried_out(turn().await), "the first turn of a new server");
    assert!(!carried_out(turn().await), "the clock did not move");

    let [acme, birch] = two_workspaces();
    let (from, to) = (acme.id, birch.id);
    server.order(WorkspaceOrder::Move { from, to }).await;
    assert!(tables.is_listed(from).await);
    assert!(carried_out(turn().await), "the clock still did not move");
    assert!(!tables.is_listed(from).await);
}
