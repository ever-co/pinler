// SPDX-License-Identifier: Apache-2.0
//! A person is gone in every module of the build, whatever is switched off, fails or stops meanwhile.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use ever_pinler_core::id::{ContactId, IdGenerator as _, SystemIds, WorkspaceId};
use ever_pinler_core::name::PartId;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Role, TestDatabase};
use ever_pinler_jobs::{HOST, JobTable, Worker, WorkerSettings};
use ever_pinler_life_cycle::erases_task;
use ever_pinler_module_api::{EraseState, OnePerson, WorkspaceOrder};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, two_workspaces};
use sea_orm::ConnectionTrait as _;
use sea_orm::sea_query::{Alias, Expr, ExprTrait as _, Query};
use serde_json::{Value, json};
use time::Duration;

use crate::support::{
    Build, Collected, Course, Keeper, LOOK, Server, Tables, add, authors, books, fill, shelves,
};

const GUEST: ContactId = ContactId(CountedIds::nth(0xA1));
/// The guest had this id before two people became one.
const BEFORE: ContactId = ContactId(CountedIds::nth(0xA2));
const SOMEBODY_ELSE: ContactId = ContactId(CountedIds::nth(0xB1));
const SITE: ProjectId = ProjectId(CountedIds::nth(0xC1));

/// No note is left.
const NOTHING: [&str; 0] = [];

const TABLES: [&str; 3] = ["authors_notes", "books_notes", "shelves_notes"];

fn everywhere() -> OnePerson {
    OnePerson {
        ids: vec![GUEST, BEFORE],
        project: None,
        before: None,
    }
}

fn in_the_site() -> OnePerson {
    OnePerson {
        project: Some(SITE),
        ..everywhere()
    }
}

fn all_three(course: &Arc<Course>) -> Vec<Keeper> {
    let modules = [books(course), authors(course), shelves(course)];
    modules.map(Keeper::about_people).into()
}

async fn started() -> (TestDatabase, Server, Tables, Arc<Course>) {
    let course = Arc::new(Course::default());
    let database = TestDatabase::migrated([]).await;
    let server = Build::of(all_three(&course));
    let server = server.start(&database, Role::Runtime).await;
    let server = server.expect("a server");
    let tables = fill(&database).await;
    (database, server, tables, course)
}

/// Another server on the same database, whose clock starts again.
async fn next_server(database: &TestDatabase, build: Build<'_>) -> Server {
    let server = build.start(database, Role::Runtime).await;
    server.expect("a server")
}

async fn note(tables: &Tables, table: &str, workspace: WorkspaceId, text: &str) {
    let note = json!({ "id": SystemIds.next(), "workspace_id": workspace, "text": text });
    let txn = tables.txn().await;
    add(&txn, table, &note).await.expect("a note");
    txn.commit().await.expect("a note");
}

/// The texts of the notes that are about a person.
async fn notes(tables: &Tables, table: &str, workspace: WorkspaceId) -> Vec<String> {
    let rows = tables.rows_of(workspace).await[table].clone();
    let texts = rows.iter().filter_map(|row| row["text"].as_str());
    let about_people = texts.filter(|text| text.contains('-'));
    about_people.map(str::to_owned).collect()
}

/// The states of the modules, by their ids.
async fn states(
    server: &Server,
    workspace: WorkspaceId,
    order: uuid::Uuid,
) -> Vec<(String, EraseState)> {
    let progress = server.progress(workspace, order).await;
    let modules = progress.expect("the order").modules.into_iter();
    modules.map(|one| (one.module, one.state)).collect()
}

/// Gone at the time of the test, to be asked once more a day later.
fn gone_once() -> EraseState {
    EraseState::GoneOnce {
        at: TEST_NOW,
        again_at: TEST_NOW + Duration::days(1),
    }
}

fn named(states: [(&str, EraseState); 3]) -> Vec<(String, EraseState)> {
    states
        .map(|(module, state)| (module.to_owned(), state))
        .into()
}

/// The row of the order that is not one of those [`fill`] wrote.
async fn order_row(tables: &Tables, order: uuid::Uuid) -> Value {
    let rows = tables.all("host_person_erases").await;
    let mut rows = rows.into_iter().filter(|row| row["id"] == json!(order));
    rows.next().expect("the order")
}

#[tokio::test]
async fn an_erased_person_is_gone_in_every_module_whoever_switched_it_off() {
    let (database, _, tables, course) = started().await;
    let [acme, birch] = two_workspaces();
    let build = Build {
        wanted: Some("authors,books"),
        ..Build::of(all_three(&course))
    };
    let server = next_server(&database, build).await;
    let off = Query::update()
        .table(Alias::new("host_parts"))
        .value(Alias::new("is_on"), false)
        .and_where(Expr::col(Alias::new("part")).eq("books"))
        .to_owned();
    let txn = tables.txn().await;
    txn.conn().execute(&off).await.expect("switched off");
    txn.commit().await.expect("switched off");
    let scope = TenantScope::for_workspace(acme.id);
    let part = PartId::from_static("books");
    let is_on = server.host.is_on(&scope, &part);
    assert_eq!(is_on.await, Ok(false));

    let of_site = format!("{GUEST} {}", SITE.0);
    let somebody_else = SOMEBODY_ELSE.to_string();
    for table in TABLES {
        for text in [
            &GUEST.to_string(),
            &BEFORE.to_string(),
            &of_site,
            &somebody_else,
        ] {
            note(&tables, table, acme.id, text).await;
        }
        note(&tables, table, birch.id, &GUEST.to_string()).await;
    }
    let order = server.erase_person(acme.id, everywhere()).await;
    let waits = ["shelves", "books", "authors"].map(|module| (module, EraseState::Waits));
    assert_eq!(states(&server, acme.id, order).await, named(waits));

    server.finish_person_erases().await;
    for table in TABLES {
        assert_eq!(
            notes(&tables, table, acme.id).await,
            [somebody_else.as_str()],
            "{table}"
        );
        let of_birch = notes(&tables, table, birch.id).await;
        assert_eq!(
            of_birch,
            [GUEST.to_string()],
            "{table} of another workspace"
        );
    }
    let progress = server.progress(acme.id, order).await.expect("the order");
    assert!(!progress.is_done(), "each is asked once more");
    assert_eq!(progress.ordered_at, TEST_NOW);
    let gone = ["shelves", "books", "authors"].map(|name| (name, gone_once()));
    assert_eq!(states(&server, acme.id, order).await, named(gone));
    let other = server.progress(birch.id, order).await;
    assert_eq!(other, None, "the order of another workspace");
}

#[tokio::test]
async fn a_module_that_fails_stops_no_other_and_is_asked_again() {
    let (_database, server, tables, course) = started().await;
    let [acme, _] = two_workspaces();
    for table in TABLES {
        note(&tables, table, acme.id, &GUEST.to_string()).await;
    }
    course.fail(Some("books erase person"));
    let order = server.erase_person(acme.id, everywhere()).await;
    server.finish_person_erases().await;
    server.finish_person_erases().await;

    let again = TEST_NOW + Duration::seconds(15);
    let expected = [
        ("shelves", gone_once()),
        ("books", EraseState::TriedAgain(again)),
        ("authors", gone_once()),
    ];
    assert_eq!(states(&server, acme.id, order).await, named(expected));
    assert_eq!(notes(&tables, "books_notes", acme.id).await.len(), 1);
    assert_eq!(notes(&tables, "authors_notes", acme.id).await, NOTHING);
    let asked = tables.all("host_person_erase_modules").await;
    let books = asked
        .iter()
        .find(|row| row["erase_id"] == json!(order) && row["module"] == "books");
    let books = books.expect("the module");
    assert_eq!(books["failed"], 1, "the second turn came too early");
    assert_eq!(books["problem"], "the shelf is stuck");

    course.fail(None);
    course.steps();
    server.clock.advance(Duration::seconds(16));
    server.finish_person_erases().await;
    assert_eq!(notes(&tables, "books_notes", acme.id).await, NOTHING);
    let steps = [
        "books erase pages",
        "books erase person",
        "books erase person",
    ];
    assert_eq!(course.steps(), steps, "the others are not asked again now");
}

/// The rows say where the pages are, so none of them goes while a page is left.
#[tokio::test]
async fn what_a_module_keeps_outside_of_the_database_goes_first() {
    let (_database, server, tables, course) = started().await;
    let [acme, _] = two_workspaces();
    note(&tables, "books_notes", acme.id, &GUEST.to_string()).await;
    course.fail(Some("books erase pages"));
    server.erase_person(acme.id, everywhere()).await;
    server.finish_person_erases().await;
    assert_eq!(notes(&tables, "books_notes", acme.id).await.len(), 1);

    course.fail(None);
    server.clock.advance(Duration::seconds(16));
    server.finish_person_erases().await;
    assert_eq!(notes(&tables, "books_notes", acme.id).await, NOTHING);
}

/// One that panics, one that does not come back and one that is never done: each of them is noted, and nobody waits.
#[tokio::test]
async fn no_module_keeps_the_others_from_erasing() {
    let (database, _, tables, course) = started().await;
    let [acme, birch] = two_workspaces();
    // The others need this time as well, on a machine that has much else to do.
    let build = Build {
        time: Some(std::time::Duration::from_secs(10)),
        ..Build::of(all_three(&course))
    };
    let server = next_server(&database, build).await;
    let step = "books erase person";
    for (fault, problem) in [
        ("panics", "it panicked"),
        ("hangs", "it did not end in its time"),
        ("goes on", "it is not done after all of its steps"),
    ] {
        match fault {
            "panics" => course.panic(Some(step)),
            "hangs" => course.stick(step),
            _ => course.never_done(step),
        }
        let mut orders = Vec::new();
        for workspace in [acme.id, birch.id] {
            for table in TABLES {
                note(&tables, table, workspace, &GUEST.to_string()).await;
            }
            orders.push(server.erase_person(workspace, everywhere()).await);
        }
        course.steps();
        server.finish_person_erases().await;
        for workspace in [acme.id, birch.id] {
            for table in ["shelves_notes", "authors_notes"] {
                let left = notes(&tables, table, workspace).await;
                assert_eq!(left, NOTHING, "{table} beside a module that {fault}");
            }
            let left = notes(&tables, "books_notes", workspace).await;
            assert_ne!(left, NOTHING, "{fault}");
        }
        let asked = tables.all("host_person_erase_modules").await;
        let books = |order| {
            let mut asked = asked.iter();
            let is_books =
                |row: &&Value| row["erase_id"] == json!(order) && row["module"] == "books";
            asked.find(is_books).map(|row| row["problem"].clone())
        };
        assert_eq!(books(orders[0]), Some(json!(problem)));
        let of_the_second = books(orders[1]);
        if fault == "hangs" {
            assert_eq!(of_the_second, None, "it cost the turn its time once");
        } else {
            assert_eq!(of_the_second, Some(json!(problem)));
        }
        course.panic(None);
    }
}

/// The server goes down between two steps. What was erased stays erased, and the next server goes on.
#[tokio::test]
async fn a_run_that_is_stopped_in_the_middle_ends_later() {
    let (database, server, tables, course) = started().await;
    let [acme, _] = two_workspaces();
    for project in [1, 2, 3] {
        let project = CountedIds::nth(project);
        note(
            &tables,
            "books_notes",
            acme.id,
            &format!("{GUEST} {project}"),
        )
        .await;
    }
    let order = server.erase_person(acme.id, everywhere()).await;
    course.stick("books erase person");
    let life = Arc::clone(&server.life);
    let working = tokio::spawn(async move { life.finish_person_erases().await });
    course.reached.notified().await;
    course.released.notify_one();
    course.reached.notified().await;
    working.abort();
    let stopped = working.await.expect_err("it was cut off");
    assert!(stopped.is_cancelled());
    assert_eq!(notes(&tables, "books_notes", acme.id).await.len(), 2);

    let build = Build::of(all_three(&Arc::default()));
    let server = next_server(&database, build).await;
    server.finish_person_erases().await;
    assert_eq!(notes(&tables, "books_notes", acme.id).await, NOTHING);
    let now = states(&server, acme.id, order).await;
    assert_eq!(
        now,
        named(["shelves", "books", "authors"].map(|one| (one, gone_once())))
    );
}

#[tokio::test]
async fn every_module_is_asked_once_more_a_day_later_and_then_the_order_names_nobody() {
    let (_database, server, tables, course) = started().await;
    let [acme, _] = two_workspaces();
    let order = server.erase_person(acme.id, everywhere()).await;
    server.finish_person_erases().await;
    // A request that knew the person before the order.
    note(&tables, "books_notes", acme.id, &GUEST.to_string()).await;
    server.clock.advance(Duration::hours(23));
    server.finish_person_erases().await;
    assert_eq!(notes(&tables, "books_notes", acme.id).await.len(), 1);
    assert_eq!(
        order_row(&tables, order).await["person"],
        json!([GUEST, BEFORE])
    );

    server.clock.advance(Duration::hours(1));
    server.finish_person_erases().await;
    assert_eq!(notes(&tables, "books_notes", acme.id).await, NOTHING);
    let row = order_row(&tables, order).await;
    assert_eq!(row["person"], json!([]));
    assert_ne!(row["done_at"], Value::Null);
    let progress = server.progress(acme.id, order).await.expect("the order");
    assert!(progress.is_done());
    assert_eq!(progress.modules.len(), 3);

    course.steps();
    server.clock.advance(Duration::days(2));
    server.finish_person_erases().await;
    assert_eq!(
        course.steps(),
        Vec::<String>::new(),
        "that was the last time"
    );
}

/// They stay in the workspace and are in the project again by the next day. What is written about them there since is
/// theirs to keep, and what an old request wrote before goes.
#[tokio::test]
async fn an_erase_in_one_project_leaves_the_others_and_what_comes_after_it() {
    let (_database, server, tables, course) = started().await;
    let [acme, _] = two_workspaces();
    let of_site = format!("{GUEST} {}", SITE.0);
    let elsewhere = format!("{GUEST} {}", CountedIds::nth(0xC2));
    for text in [&of_site, &elsewhere] {
        note(&tables, "books_notes", acme.id, text).await;
    }
    let order = server.erase_person(acme.id, in_the_site()).await;
    server.finish_person_erases().await;
    assert_eq!(
        notes(&tables, "books_notes", acme.id).await,
        [elsewhere.as_str()]
    );
    let theirs = json!([GUEST, BEFORE]);
    assert_eq!(order_row(&tables, order).await["person"], theirs);

    let newer = format!("{of_site} later");
    for text in [&of_site, &newer] {
        note(&tables, "books_notes", acme.id, text).await;
    }
    course.is_back.store(true, Ordering::SeqCst);
    server.clock.advance(Duration::days(1));
    server.finish_person_erases().await;
    let mut left = notes(&tables, "books_notes", acme.id).await;
    left.sort_unstable();
    let mut kept = [newer, elsewhere];
    kept.sort_unstable();
    assert_eq!(left, kept);
    assert_eq!(order_row(&tables, order).await["person"], json!([]));

    // Somebody who is back at once is asked for once, because whatever comes later is meant to stay.
    let order = server.erase_person(acme.id, in_the_site()).await;
    server.finish_person_erases().await;
    let progress = server.progress(acme.id, order).await;
    assert!(progress.expect("the order").is_done());
    assert_eq!(notes(&tables, "books_notes", acme.id).await.len(), 2);
}

/// Somebody can add them again while a step works, and nobody looks a second time in that step. What is written from the
/// moment it began stays, and what an old request wrote before goes with the next asking.
#[tokio::test]
async fn an_erase_in_one_project_takes_only_what_is_older_than_its_step() {
    let (_database, server, _, course) = started().await;
    let [acme, _] = two_workspaces();
    let limits = || std::mem::take(&mut *course.limits.lock().expect("the limits"));
    server.erase_person(acme.id, in_the_site()).await;
    server.clock.advance(Duration::hours(1));
    server.finish_person_erases().await;
    assert_eq!(limits(), [Some(TEST_NOW + Duration::hours(1))]);
    course.is_back.store(true, Ordering::SeqCst);
    server.clock.advance(Duration::days(1));
    server.finish_person_erases().await;
    assert_eq!(limits(), [Some(TEST_NOW)], "they are back since the order");

    server.erase_person(acme.id, everywhere()).await;
    server.finish_person_erases().await;
    assert_eq!(limits(), [None], "nobody is back under an id that is gone");
}

/// The workspace they move into erased them before, and the notes that come along name them again.
#[tokio::test]
async fn a_move_can_order_an_erase_where_it_goes() {
    let (_database, server, tables, course) = started().await;
    let [acme, birch] = two_workspaces();
    note(&tables, "books_notes", acme.id, &GUEST.to_string()).await;
    *course.erased_before.lock().expect("who") = Some(everywhere());
    let (from, to) = (acme.id, birch.id);
    server.order(WorkspaceOrder::Move { from, to }).await;
    server.finish_orders().await;
    assert_eq!(notes(&tables, "books_notes", birch.id).await.len(), 1);
    server.finish_person_erases().await;
    assert_eq!(notes(&tables, "books_notes", birch.id).await, NOTHING);
}

/// The person who erased somebody reads where to look, on the order and in what is given out, also after everything else
/// is done.
#[tokio::test]
async fn a_module_that_cannot_be_asked_is_named_with_where_to_look() {
    let (database, _, _, course) = started().await;
    let [acme, _] = two_workspaces();
    let modules = vec![
        books(&course).about_people(),
        authors(&course).about_people(),
        shelves(&course).not_asked(),
    ];
    let server = next_server(&database, Build::of(modules)).await;
    let look = EraseState::NotAsked(LOOK.to_owned());
    let order = server.erase_person(acme.id, everywhere()).await;
    let waits = [
        ("shelves", look.clone()),
        ("books", EraseState::Waits),
        ("authors", EraseState::Waits),
    ];
    assert_eq!(states(&server, acme.id, order).await, named(waits));
    server.finish_person_erases().await;
    server.clock.advance(Duration::days(1));
    server.finish_person_erases().await;
    let progress = server.progress(acme.id, order).await;
    assert!(progress.expect("the order").is_done());
    let over = [
        ("shelves", look.clone()),
        ("books", EraseState::Gone(TEST_NOW)),
        ("authors", EraseState::Gone(TEST_NOW)),
    ];
    assert_eq!(states(&server, acme.id, order).await, named(over.clone()));

    let scope = TenantScope::for_workspace(acme.id);
    let mut sink = Collected::default();
    let data = server.authors().person_data();
    let left_out = data.export(&scope, &everywhere(), &mut sink).await;
    let left_out = left_out.expect("everything else").into_iter();
    let left_out: Vec<_> = left_out.map(|one| (one.module, one.state)).collect();
    assert_eq!(left_out, [("shelves".to_owned(), look)]);

    // A later build finds its notes. What this order says about it stays, and a new order asks it.
    let server = next_server(&database, Build::of(all_three(&course))).await;
    assert_eq!(states(&server, acme.id, order).await, named(over));
    let order = server.erase_person(acme.id, everywhere()).await;
    let waits = ["shelves", "books", "authors"].map(|module| (module, EraseState::Waits));
    assert_eq!(states(&server, acme.id, order).await, named(waits));
}

/// It erases what the ids find, and the order says where to look for the rest from the first moment to the last.
#[tokio::test]
async fn a_module_that_finds_a_part_erases_it_and_says_where_to_look() {
    let (database, _, tables, course) = started().await;
    let [acme, _] = two_workspaces();
    note(&tables, "shelves_notes", acme.id, &GUEST.to_string()).await;
    let modules = vec![
        books(&course).about_people(),
        authors(&course).about_people(),
        shelves(&course).finds_a_part(),
    ];
    let server = next_server(&database, Build::of(modules)).await;
    let shelves = async |order| {
        let progress = server.progress(acme.id, order).await.expect("the order");
        let looks = progress.modules.iter().filter(|one| one.look.is_some());
        assert_eq!(looks.count(), 1, "only the shelves");
        let shelves = progress.modules[0].clone();
        assert_eq!(shelves.look.as_deref(), Some(LOOK));
        (shelves.module, shelves.state)
    };
    let is = |state| ("shelves".to_owned(), state);

    let scope = TenantScope::for_workspace(acme.id);
    let mut sink = Collected::default();
    let data = server.authors().person_data();
    let left_out = data.export(&scope, &everywhere(), &mut sink).await;
    let left_out = left_out.expect("everything").into_iter();
    let left_out: Vec<_> = left_out.map(|one| (one.module, one.state)).collect();
    assert_eq!(left_out, [is(EraseState::NotAsked(LOOK.to_owned()))]);
    assert_eq!(sink.0["shelves_notes"].len(), 1, "what it finds is in it");

    course.fail(Some("shelves erase person"));
    let order = server.erase_person(acme.id, everywhere()).await;
    assert_eq!(shelves(order).await, is(EraseState::Waits));
    server.finish_person_erases().await;
    let again = TEST_NOW + Duration::seconds(15);
    assert_eq!(shelves(order).await, is(EraseState::TriedAgain(again)));
    course.fail(None);
    server.clock.advance(Duration::seconds(16));
    server.finish_person_erases().await;
    assert_eq!(notes(&tables, "shelves_notes", acme.id).await, NOTHING);
    server.clock.advance(Duration::days(1));
    server.finish_person_erases().await;
    let gone = EraseState::Gone(TEST_NOW + Duration::seconds(16));
    assert_eq!(shelves(order).await, is(gone));
    let progress = server.progress(acme.id, order).await;
    assert!(progress.expect("the order").is_done());
}

/// It was not asked by the build before, and the order was still open when it could be.
#[tokio::test]
async fn an_open_order_asks_a_module_as_soon_as_it_can_be_asked() {
    let (database, _, tables, course) = started().await;
    let [acme, _] = two_workspaces();
    note(&tables, "shelves_notes", acme.id, &GUEST.to_string()).await;
    let modules = vec![
        books(&course).about_people(),
        authors(&course).about_people(),
        shelves(&course).not_asked(),
    ];
    let server = next_server(&database, Build::of(modules)).await;
    server.erase_person(acme.id, everywhere()).await;
    server.finish_person_erases().await;
    assert_eq!(notes(&tables, "shelves_notes", acme.id).await.len(), 1);
    let server = next_server(&database, Build::of(all_three(&course))).await;
    server.finish_person_erases().await;
    assert_eq!(notes(&tables, "shelves_notes", acme.id).await, NOTHING);
}

/// Nobody in this build knows what the tables of shelves hold about the person.
#[tokio::test]
async fn an_order_stays_open_for_a_module_that_is_not_in_this_build() {
    let (database, _, tables, course) = started().await;
    let [acme, _] = two_workspaces();
    for table in TABLES {
        note(&tables, table, acme.id, &GUEST.to_string()).await;
    }
    let build = Build::of(vec![
        books(&course).about_people(),
        authors(&course).about_people(),
    ]);
    let server = next_server(&database, build).await;
    let order = server.erase_person(acme.id, everywhere()).await;
    let expected = |state: EraseState| {
        named([
            ("books", state.clone()),
            ("authors", state),
            ("shelves", EraseState::NotInBuild),
        ])
    };
    let listed = states(&server, acme.id, order).await;
    assert_eq!(listed, expected(EraseState::Waits), "from the first moment");
    server.finish_person_erases().await;
    let listed = states(&server, acme.id, order).await;
    assert_eq!(listed, expected(gone_once()));
    server.clock.advance(Duration::days(2));
    server.finish_person_erases().await;
    let listed = states(&server, acme.id, order).await;
    assert_eq!(listed, expected(EraseState::Gone(TEST_NOW)));
    assert_eq!(order_row(&tables, order).await["done_at"], Value::Null);
    let scope = TenantScope::for_workspace(acme.id);
    let mut sink = Collected::default();
    let data = server.authors().person_data();
    let left_out = data.export(&scope, &everywhere(), &mut sink).await;
    let [shelves] = <[_; 1]>::try_from(left_out.expect("the rest")).expect("one module");
    assert_eq!(
        (&*shelves.module, shelves.state),
        ("shelves", EraseState::NotInBuild)
    );

    let server = next_server(&database, Build::of(all_three(&course))).await;
    server.clock.advance(Duration::days(3));
    server.finish_person_erases().await;
    assert_eq!(notes(&tables, "shelves_notes", acme.id).await, NOTHING);
    server.clock.advance(Duration::days(1));
    server.finish_person_erases().await;
    let progress = server.progress(acme.id, order).await;
    assert!(progress.expect("the order").is_done());
    assert_ne!(order_row(&tables, order).await["done_at"], Value::Null);
}

#[tokio::test]
async fn an_order_counts_with_its_transaction_and_wakes_the_task() {
    let (database, server, tables, _) = started().await;
    let [acme, _] = two_workspaces();
    let db = database.app_as(Role::Runtime).await;
    let queue = JobTable::new(db, server.clock.clone(), Arc::new(SystemIds));
    let switches = Arc::clone(&server.host);
    let worker = Worker::new(queue, switches, WorkerSettings::default());
    let erases = erases_task(Arc::clone(&server.life));
    let worker = worker.with(&HOST, &(), Vec::new(), vec![erases]);
    let turn = async || worker.run_due_tasks_by_name().await.expect("a turn");
    let carried_out = |ran: Vec<String>| ran.iter().any(|name| name == "host/finish-person-erases");
    assert!(carried_out(turn().await), "the first turn of a new server");

    let before = tables.all("host_person_erases").await;
    let scope = TenantScope::for_workspace(acme.id);
    let cx = server.authors();
    let txn = cx.txn(&scope).await.expect("a transaction");
    let undone = cx.person_data().erase(&txn, everywhere()).await;
    undone.expect("an order");
    txn.rollback().await.expect("undone");
    assert_eq!(tables.all("host_person_erases").await, before);
    assert!(!carried_out(turn().await), "nobody ordered anything");

    note(&tables, "books_notes", acme.id, &GUEST.to_string()).await;
    server.erase_person(acme.id, everywhere()).await;
    assert!(carried_out(turn().await), "the clock did not move");
    assert_eq!(notes(&tables, "books_notes", acme.id).await, NOTHING);
}

#[tokio::test]
async fn what_every_module_holds_about_a_person_comes_into_one_sink() {
    let (database, _, tables, course) = started().await;
    let [acme, birch] = two_workspaces();
    let build = Build {
        wanted: Some("authors,books"),
        ..Build::of(all_three(&course))
    };
    let server = next_server(&database, build).await;
    for table in TABLES {
        note(&tables, table, acme.id, &GUEST.to_string()).await;
        note(&tables, table, acme.id, &SOMEBODY_ELSE.to_string()).await;
        note(&tables, table, birch.id, &GUEST.to_string()).await;
    }
    let scope = TenantScope::for_workspace(acme.id);
    let data = server.authors().person_data();
    let mut sink = Collected::default();
    let exported = data.export(&scope, &everywhere(), &mut sink).await;
    assert_eq!(exported.expect("everything"), [], "nobody is left out");
    let written: Vec<_> = sink.0.keys().map(String::as_str).collect();
    assert_eq!(written, TABLES, "also of a module the operator left out");
    for rows in sink.0.values() {
        assert_eq!(rows, &[json!({ "text": GUEST })]);
    }

    course.fail(Some("shelves export person"));
    let mut sink = Collected::default();
    let failed = data.export(&scope, &everywhere(), &mut sink).await;
    let failed = failed.expect_err("a part would look whole");
    assert_eq!(failed.to_string(), "shelves: the shelf is stuck");
}
