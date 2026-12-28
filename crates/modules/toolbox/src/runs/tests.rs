// SPDX-License-Identifier: Apache-2.0
//! No workspace sees or changes the runs of another, and the runs go with their workspace.

use ever_pinler_catalog_api::Cost;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::CallError;
use ever_pinler_core::id::{
    AssistantRunId, ContactId, IdGenerator as _, KeyId, PersonId, SystemIds,
};
use ever_pinler_core::name::{ModuleId, TableName};
use ever_pinler_core::principal::{Caller, Person, Principal, Role, WorksFor};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_db::testing::{Probe, TestDatabase};
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{
    Erasing, ExportSink, Module as _, ModuleContext, OnePerson, PersonPlan, Personal, PlanError,
};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use ever_pinler_tool_runner_api::{Found, INPUT_REFUSED, Outcome, RunAnswer};
use sea_orm::prelude::Uuid;
use serde_json::{Value, json};

use super::calls::{After, Then, written_once};
use super::job::to_erase;
use super::store::{
    add, add_once, by_key, empty, empty_of_person, erase_ended, find, list, of_person, of_project,
    of_the_page, save, save_after_all,
};
use super::table::Model;
use super::{fail, move_on, pass_over, settle, starter_named, starter_of};
use crate::budgets::{self, WORKSPACE};
use crate::connections;
use crate::data::run_row;
use crate::migrations::{RECIPE_RUNS, RUNS};
use crate::own;
use crate::people;
use crate::recipes;
use crate::{ID, ToolboxModule};

const PROJECT: Uuid = Uuid::from_u128(0x9A0);

fn run() -> Model {
    Model {
        id: SystemIds.next(),
        workspace_id: Uuid::nil(),
        tool: "delta.page-read".to_owned(),
        job: Some("page.text.read".to_owned()),
        service: "delta".to_owned(),
        key: "none".to_owned(),
        started_by: "owner".to_owned(),
        state: "working".to_owned(),
        input: json!({ "url": "https://example.com" }),
        result: None,
        rows: None,
        total: None,
        next: None,
        raw: None,
        cost_usd: None,
        cost: json!([]),
        calls: 0,
        work: None,
        error_code: None,
        error: None,
        personal: false,
        started_at: TEST_NOW,
        finished_at: None,
        keep_until: TEST_NOW,
        tried: json!([]),
        next_tools: json!([]),
        left_out: json!([]),
        not_kept: json!([]),
        most_usd: None,
        held_usd: None,
        request_key: None,
        project_id: None,
        what_for: None,
        writes: 0,
        is_asking: false,
        asked_at: None,
        work_until: None,
        person_gone: false,
    }
}

/// A run another module asked for.
fn asked_for() -> Model {
    Model {
        request_key: Some("people:search:1".to_owned()),
        project_id: Some(PROJECT),
        what_for: Some(json!({ "module": "people", "kind": "search", "id": PROJECT })),
        ..run()
    }
}

#[tokio::test]
async fn no_workspace_sees_or_changes_the_runs_of_another() {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let probe = Probe::start(&database, fill).await.expect("no leak");
    let theirs = probe.ids_of_the_other(&RUNS).await.expect("their runs")[0];
    probe
        .read("the runs", async |txn: &TenantTxn| list(txn, 10, 0).await)
        .await
        .expect("no leak");
    probe
        .read("a run of theirs", async |txn: &TenantTxn| {
            find(txn, theirs).await
        })
        .await
        .expect("no leak");
    let [_, birch] = two_workspaces();
    let changes = async |txn: &TenantTxn| {
        let mut changed = run();
        changed.id = theirs;
        changed.workspace_id = birch.id.uuid();
        changed.state = "failed".to_owned();
        save(txn, changed).await
    };
    probe
        .write("save a run of theirs", changes)
        .await
        .expect("no leak");
    let late = async |txn: &TenantTxn| {
        let mut late = run();
        late.id = theirs;
        late.workspace_id = birch.id.uuid();
        save_after_all(txn, late).await
    };
    probe
        .write("write a late answer on a run of theirs", late)
        .await
        .expect("no leak");
    probe
        .write("add a run", async |txn: &TenantTxn| add(txn, run()).await)
        .await
        .expect("no leak");
    let later = TEST_NOW + time::Duration::DAY;
    let erase = async |txn: &TenantTxn| erase_ended(txn, later).await;
    probe
        .write("erase the runs whose time is over", erase)
        .await
        .expect("no leak");
}

#[tokio::test]
async fn no_workspace_sees_or_changes_the_choices_of_another() {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let probe = Probe::start(&database, fill).await.expect("no leak");
    let all = async |txn: &TenantTxn| budgets::all(txn).await;
    probe.read("the budgets", all).await.expect("no leak");
    let since = TEST_NOW - time::Duration::DAY;
    let spent = async |txn: &TenantTxn| budgets::spent(txn, since, WORKSPACE, None).await;
    probe.read("what was spent", spent).await.expect("no leak");
    let change = async |txn: &TenantTxn| budgets::set(txn, budget(Some(1.0))).await;
    probe
        .write("set the budget", change)
        .await
        .expect("no leak");
    let services = async |txn: &TenantTxn| own::all(txn).await;
    probe
        .read("the own services", services)
        .await
        .expect("no leak");
    let others = async |txn: &TenantTxn| own::others(txn, "zeta").await;
    probe
        .read("how many own services", others)
        .await
        .expect("no leak");
    let write = async |txn: &TenantTxn| own::set(txn, service()).await;
    probe
        .write("write an own service", write)
        .await
        .expect("no leak");
    let switched = async |txn: &TenantTxn| people::changes(txn, 10).await;
    probe
        .read("the changes of people search", switched)
        .await
        .expect("no leak");
    let on = async |txn: &TenantTxn| people::is_on_in(txn).await;
    probe
        .read("whether people search is on", on)
        .await
        .expect("no leak");
    let switch_it = async |txn: &TenantTxn| people::add(txn, switch()).await;
    probe
        .write("turn people search on", switch_it)
        .await
        .expect("no leak");
    let connected = async |txn: &TenantTxn| connections::all(txn).await;
    probe
        .read("the connections", connected)
        .await
        .expect("no leak");
    let one = async |txn: &TenantTxn| connections::find(txn, "social").await;
    probe.read("a connection", one).await.expect("no leak");
    let connect = async |txn: &TenantTxn| connections::save(txn, connection()).await;
    probe
        .write("connect a service", connect)
        .await
        .expect("no leak");
    let disconnect = async |txn: &TenantTxn| connections::remove(txn, "social").await;
    probe
        .write("disconnect a service", disconnect)
        .await
        .expect("no leak");
    let remove = async |txn: &TenantTxn| own::remove(txn, "zeta").await;
    probe
        .write("take an own service away", remove)
        .await
        .expect("no leak");
}

#[tokio::test]
async fn no_workspace_sees_or_uses_the_key_of_a_run_of_another() {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let fill = async |txn: &TenantTxn| fill_with(txn, asked_for()).await;
    let probe = Probe::start(&database, fill).await.expect("no leak");
    let theirs = probe.ids_of_the_other(&RUNS).await.expect("their runs")[0];
    let key = Some("people:search:1");
    let by_its_key = async |txn: &TenantTxn| by_key(txn, key).await;
    probe
        .read("the run with a key", by_its_key)
        .await
        .expect("no leak");
    let keys = || vec!["people:search:1".to_owned()];
    let in_project = async |txn: &TenantTxn| of_project(txn, PROJECT, (vec![theirs], keys())).await;
    probe
        .read("the runs of a project", in_project)
        .await
        .expect("no leak");
    let person = jane(&[PROJECT], None);
    let of_them = async |txn: &TenantTxn| of_person(txn, &person).await;
    probe
        .read("the runs for a person", of_them)
        .await
        .expect("no leak");
    let emptied = async |txn: &TenantTxn| empty_of_person(txn, &person).await;
    probe
        .write("empty the runs for a person", emptied)
        .await
        .expect("no leak");
    let one_of_theirs = Model {
        id: theirs,
        ..asked_for()
    };
    let ended = async |txn: &TenantTxn| empty(txn, &one_of_theirs, TEST_NOW).await;
    probe
        .write("end a run of theirs without its content", ended)
        .await
        .expect("no leak");
    let shown = async |txn: &TenantTxn| of_the_page(txn, theirs).await;
    probe
        .read("a run of theirs on the page", shown)
        .await
        .expect("no leak");
    let again = async |txn: &TenantTxn| {
        let mut next = asked_for();
        next.request_key = Some("people:search:2".to_owned());
        add_once(txn, next).await
    };
    probe
        .write("add a run with a key", again)
        .await
        .expect("no leak");
}

#[test]
fn whoever_a_module_names_has_the_name_they_have_on_the_page() {
    let [acme, _] = two_workspaces();
    let person = Person {
        id: PersonId(SystemIds.next()),
        own_workspace: acme.id,
        role: Role::Editor,
    };
    let assistant = Caller::Assistant {
        assistant: None,
        run: AssistantRunId(SystemIds.next()),
        works_for: WorksFor::Account(person.clone()),
    };
    let callers = [
        Caller::Account(person),
        Caller::LocalOwner,
        Caller::OperatorKey,
        assistant,
    ];
    for caller in callers {
        let caller = Principal {
            workspace: acme.clone(),
            caller,
        };
        let actor = Actor::of(&caller).expect("somebody who may act");
        assert_eq!(starter_named(&actor), starter_of(&caller));
    }
    let key = Actor::Key {
        key: KeyId(PROJECT),
        made_by: None,
    };
    assert_eq!(starter_named(&key), format!("key:{PROJECT}"));
    let people = Actor::Module(ModuleId::from_static("people"));
    assert_eq!(starter_named(&people), "module:people");
}

#[tokio::test]
async fn a_key_is_one_run_and_a_run_ends_once() {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let db = database.app().await;
    let scope = ever_pinler_core::scope::TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = db.tenant_txn(&scope).await.expect("a transaction");
    let first = add_once(&txn, asked_for()).await.expect("written");
    let first = first.expect("the first run");
    let second = add_once(&txn, asked_for()).await.expect("asked");
    assert_eq!(second, None, "the key is taken");
    let mut ended = first.clone();
    ended.state = "found".to_owned();
    let saved = save(&txn, ended.clone()).await.expect("written");
    ended.writes = 1;
    assert_eq!(saved, Some(ended.clone()));
    let mut late = first;
    late.state = "failed".to_owned();
    assert_eq!(save(&txn, late).await.expect("asked"), None);
    let kept = find(&txn, ended.id).await.expect("read");
    assert_eq!(kept, Some(ended), "others were told of this end");
}

#[tokio::test]
async fn nobody_writes_over_what_somebody_else_wrote_and_a_late_answer_counts() {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let db = database.app().await;
    let txn = db.tenant_txn(&scope).await.expect("a transaction");
    let read = add(&txn, run()).await.expect("written");
    let mut held = read.clone();
    held.held_usd = Some(0.01);
    held.is_asking = true;
    let held = save(&txn, held).await.expect("written");
    let held = held.expect("nobody wrote it meanwhile");
    let again = save(&txn, read).await.expect("asked");
    assert_eq!(again, None, "it was read before the call went out");

    let mut stopped = held.clone();
    let error = CallError::permanent("stopped", "the server went away");
    fail(&mut stopped, &error, TEST_NOW);
    let stopped = save(&txn, stopped).await.expect("written");
    assert!(stopped.is_some(), "nobody knew the answer");
    let mut answered = held;
    answered.state = "found".to_owned();
    answered.cost_usd = Some(0.01);
    let late = save(&txn, answered.clone()).await.expect("asked");
    assert_eq!(late, None, "it has an end");
    let late = save_after_all(&txn, answered.clone()).await;
    let late = late.expect("written").expect("the answer that came late");
    assert_eq!((late.state.as_str(), late.cost_usd), ("found", Some(0.01)));
    let twice = save_after_all(&txn, answered).await.expect("asked");
    assert_eq!(twice, None, "an answer is written once");
}

#[tokio::test]
async fn two_checks_of_the_budgets_of_one_workspace_wait_for_each_other() {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let db = database.app().await;
    let scope = ever_pinler_core::scope::TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = db.tenant_txn(&scope).await.expect("a transaction");
    budgets::set(&txn, budget(Some(1.0)))
        .await
        .expect("a budget");
    txn.commit().await.expect("kept");
    let first = db.tenant_txn(&scope).await.expect("a transaction");
    let asked = budgets::Asked::new("owner", Some(0.6));
    let checked = budgets::check(&first, &asked, TEST_NOW)
        .await
        .expect("read");
    assert!(checked.is_ok(), "the first run fits");
    let mut held = run();
    held.held_usd = Some(0.6);
    add(&first, held).await.expect("written");
    let (second_db, second_scope) = (db.clone(), scope);
    let second = tokio::spawn(async move {
        let txn = second_db
            .tenant_txn(&second_scope)
            .await
            .expect("a transaction");
        let asked = budgets::Asked::new("owner", Some(0.6));
        let checked = budgets::check(&txn, &asked, TEST_NOW).await.expect("read");
        txn.rollback().await.expect("undone");
        checked
    });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(
        !second.is_finished(),
        "the second check waits for the first run to be written"
    );
    first.commit().await.expect("kept");
    let checked = second.await.expect("the second check");
    assert!(checked.is_err(), "and then counts what the first run holds");
}

fn switch() -> crate::people::table::Model {
    crate::people::table::Model {
        id: SystemIds.next(),
        workspace_id: Uuid::nil(),
        turned_on: true,
        purpose: Some("Find the buyers of our plans at example.com.".to_owned()),
        changed_by: "owner".to_owned(),
        changed_at: TEST_NOW,
    }
}

fn connection() -> crate::connections::table::Model {
    crate::connections::table::Model {
        id: SystemIds.next(),
        workspace_id: Uuid::nil(),
        service: "social".to_owned(),
        open: json!({ "server": "https://social.example" }),
        sealed_keys: Some(b"sealed".to_vec()),
        changed_by: "owner".to_owned(),
        changed_at: TEST_NOW,
    }
}

fn budget(day_usd: Option<f64>) -> crate::budgets::table::Model {
    crate::budgets::table::Model {
        id: SystemIds.next(),
        workspace_id: Uuid::nil(),
        holder: WORKSPACE.to_owned(),
        day_usd,
        month_usd: None,
        changed_at: TEST_NOW,
        changed_by: "owner".to_owned(),
    }
}

/// A row in every table of the module.
async fn fill(txn: &TenantTxn) -> Result<(), ever_pinler_db::DbErr> {
    fill_with(txn, run()).await
}

async fn fill_with(txn: &TenantTxn, run: Model) -> Result<(), ever_pinler_db::DbErr> {
    add(txn, run).await?;
    budgets::set(txn, budget(Some(5.0))).await?;
    own::set(txn, service()).await?;
    people::add(txn, switch()).await?;
    connections::save(txn, connection()).await?;
    recipes::add(txn, recipe_run()).await.map(drop)
}

#[tokio::test]
async fn no_workspace_sees_or_changes_the_recipe_runs_of_another() {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let probe = Probe::start(&database, fill).await.expect("no leak");
    let later = TEST_NOW + time::Duration::DAY;
    let theirs = probe
        .ids_of_the_other(&RECIPE_RUNS)
        .await
        .expect("their runs of recipes")[0];
    let listed = async |txn: &TenantTxn| recipes::list(txn, 10, 0).await;
    probe
        .read("the runs of recipes", listed)
        .await
        .expect("no leak");
    let found = async |txn: &TenantTxn| recipes::find(txn, theirs).await;
    probe
        .read("a run of a recipe of theirs", found)
        .await
        .expect("no leak");
    let changed = async |txn: &TenantTxn| {
        let mut changed = recipe_run();
        changed.id = theirs;
        changed.workspace_id = two_workspaces()[1].id.uuid();
        recipes::save(txn, changed).await
    };
    probe
        .write("save a run of a recipe of theirs", changed)
        .await
        .expect("no leak");
    let added = async |txn: &TenantTxn| recipes::add(txn, recipe_run()).await;
    probe
        .write("add a run of a recipe", added)
        .await
        .expect("no leak");
    let erased = async |txn: &TenantTxn| recipes::erase_ended(txn, later).await;
    probe
        .write("erase the runs of recipes whose time is over", erased)
        .await
        .expect("no leak");
}

fn recipe_run() -> recipes::table::Model {
    let recipe: ever_pinler_catalog_api::Recipe = serde_json::from_value(json!({
        "kind": "recipe", "version": 1, "id": "lead-list", "title": "Leads", "about": "Leads.",
        "input": { "type": "object" }, "steps": [], "result": { "rows": "input" }
    }))
    .expect("a recipe");
    let started = "owner".to_owned();
    recipes::begun(
        SystemIds.next(),
        &recipe,
        serde_json::Map::new(),
        false,
        None,
        started,
        TEST_NOW,
    )
}

fn service() -> own::table::Model {
    own::table::Model {
        id: SystemIds.next(),
        workspace_id: Uuid::nil(),
        service: "zeta".to_owned(),
        files: json!({ "providers/zeta/provider.yaml": "kind: provider" }),
        changed_at: TEST_NOW,
        changed_by: "owner".to_owned(),
    }
}

#[test]
fn the_runs_of_a_day_are_erased_together_the_night_after() {
    let mut one = run();
    one.keep_until = time::macros::datetime!(2026-05-31 09:00 UTC);
    let mut other = one.clone();
    other.keep_until = time::macros::datetime!(2026-05-31 23:59 UTC);
    let (first, second) = (to_erase(&one), to_erase(&other));
    let midnight = time::macros::datetime!(2026-06-01 00:00 UTC);
    assert_eq!(first.run_at, Some(midnight));
    assert_eq!((first.key, first.record), (second.key, second.record));
}

#[tokio::test]
async fn runs_whose_time_ended_while_the_module_was_off_are_erased_when_it_is_on_again() {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let host = TestHost::new(database.app().await);
    let cx = host.context(&ToolboxModule);
    let [acme, birch] = two_workspaces();
    let scope = TenantScope::for_workspace(acme.id);
    let txn = cx.txn(&scope).await.expect("a transaction");
    add(&txn, run()).await.expect("a run");
    txn.commit().await.expect("kept");
    for workspace in [&acme, &birch] {
        host.switched(&ToolboxModule, workspace, &ID, true).await;
    }
    let jobs = host.jobs();
    assert_eq!(jobs.len(), 1, "nothing of the other workspace ended");
    assert_eq!(jobs[0].record, Some(acme.id.uuid()));

    let declared = ToolboxModule.jobs();
    let of_kind = declared.iter().find(|one| one.kind == jobs[0].kind);
    let done = of_kind.expect("its handler").handler.run(&cx, &jobs[0]);
    done.await.expect("the runs are erased");
    let txn = cx.txn(&scope).await.expect("a transaction");
    assert_eq!(list(&txn, 10, 0).await.expect("the runs").len(), 0);
}

/// What is left of a run once its content went.
fn left_of(run: &Model) -> Value {
    json!({
        "state": run.state, "key": run.request_key, "whatFor": run.what_for, "tool": run.tool,
        "costUsd": run.cost_usd, "heldUsd": run.held_usd,
        "content": [run.input, run.result, run.raw, run.error, run.tried, run.left_out],
    })
}

/// The same for a run that was paid and is about `whom`.
fn erased(whom: Uuid) -> Value {
    json!({
        "state": "erased", "key": "people:search:1",
        "whatFor": { "module": "people", "kind": "person", "id": whom }, "tool": "delta.page-read",
        "costUsd": 0.02, "heldUsd": null, "content": [{}, null, null, null, [], []],
    })
}

/// A run for a person that found something and was paid.
fn paid_for(whom: Uuid) -> Model {
    Model {
        state: "found".to_owned(),
        input: json!({ "fullName": "Jane Roe" }),
        result: Some(json!({ "email": "jane@roe.test" })),
        raw: Some(json!({ "email": "jane@roe.test" })),
        key: "own".to_owned(),
        cost_usd: Some(0.02),
        what_for: Some(json!({ "module": "people", "kind": "person", "id": whom })),
        tried: json!([{ "tool": "alpha.email-find", "state": "nothing", "calls": 1 }]),
        left_out: json!(["fullName"]),
        personal: true,
        finished_at: Some(TEST_NOW),
        ..asked_for()
    }
}

#[tokio::test]
async fn a_key_stays_taken_after_the_time_of_its_run_and_its_cost_is_kept() {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let db = database.app().await;
    let txn = db.tenant_txn(&scope).await.expect("a transaction");
    let whom = SystemIds.next();
    let paid = add(&txn, paid_for(whom)).await.expect("a run");
    let of_the_page = add(&txn, run()).await.expect("a run");
    let later = TEST_NOW + time::Duration::DAY;
    assert_eq!(erase_ended(&txn, later).await.expect("erased"), 2);
    let kept = by_key(&txn, Some("people:search:1")).await.expect("read");
    let kept = kept.expect("the key still names its run");
    assert_eq!((kept.id, left_of(&kept)), (paid.id, erased(whom)));
    let again = add_once(&txn, asked_for()).await.expect("asked");
    assert_eq!(again, None, "nobody pays a second time under this key");
    let gone = find(&txn, of_the_page.id).await.expect("read");
    assert_eq!(gone, None, "a run without a key goes as a whole");
    assert_eq!(erase_ended(&txn, later).await.expect("erased"), 0);
}

fn person_plan() -> std::sync::Arc<dyn PersonPlan> {
    let plan = ToolboxModule.data_plan().expect("a plan");
    match plan.personal() {
        Personal::Held(plan) => plan,
        other => panic!("the runs hold something about people, the plan says {other:?}"),
    }
}

async fn erase_all(
    cx: &ModuleContext,
    txn: &TenantTxn,
    person: &OnePerson,
) -> Result<(), PlanError> {
    let plan = person_plan();
    while plan.erase_person(cx, txn, person).await? == Erasing::More {}
    Ok(())
}

fn jane(ids: &[Uuid], project: Option<Uuid>) -> OnePerson {
    OnePerson {
        ids: ids.iter().copied().map(ContactId).collect(),
        project: project.map(ProjectId),
        before: None,
    }
}

#[tokio::test]
async fn the_content_of_a_run_goes_with_the_person_it_was_for() {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let host = TestHost::new(database.app().await);
    let cx = host.context(&ToolboxModule);
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = cx.txn(&scope).await.expect("a transaction");
    let [now, before, other] = [SystemIds.next(), SystemIds.next(), SystemIds.next()];
    let elsewhere = SystemIds.next();
    let mut runs = Vec::new();
    for (count, whom) in [now, before, other, now].into_iter().enumerate() {
        let mut run = paid_for(whom);
        run.request_key = Some(format!("people:fill:{count}"));
        run.project_id = Some(if count == 3 { elsewhere } else { PROJECT });
        runs.push(add(&txn, run).await.expect("a run"));
    }
    let in_project = jane(&[now, before], Some(PROJECT));
    let mut told = Rows(Vec::new());
    let plan = person_plan();
    let export = plan.export_person(&cx, &txn, &in_project, &mut told).await;
    export.expect("what is held about them");
    let results: Vec<&Value> = told.0.iter().map(|row| &row["result"]).collect();
    let email = json!({ "email": "jane@roe.test" });
    assert_eq!(results, [&email, &email]);

    erase_all(&cx, &txn, &in_project).await.expect("erased");
    let mut states = Vec::new();
    for run in &runs {
        let run = find(&txn, run.id).await.expect("read").expect("the row");
        states.push(run.state);
    }
    assert_eq!(states, ["erased", "erased", "found", "found"]);
    let first = find(&txn, runs[0].id).await.expect("read");
    let mut expected = erased(now);
    expected["key"] = json!("people:fill:0");
    assert_eq!(left_of(&first.expect("the row")), expected);

    let everywhere = jane(&[now, before], None);
    erase_all(&cx, &txn, &everywhere).await.expect("erased");
    let last = find(&txn, runs[3].id).await.expect("read");
    assert_eq!(last.expect("the row").state, "erased");
    let theirs = find(&txn, runs[2].id).await.expect("read");
    assert_eq!(theirs.as_ref(), Some(&runs[2]), "somebody else stays");
}

#[tokio::test]
async fn a_run_for_somebody_who_is_back_in_a_project_stays() {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let host = TestHost::new(database.app().await);
    let cx = host.context(&ToolboxModule);
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = cx.txn(&scope).await.expect("a transaction");
    let whom = SystemIds.next();
    let back_at = TEST_NOW + time::Duration::HOUR;
    let mut newer = paid_for(whom);
    newer.request_key = Some("people:search:2".to_owned());
    newer.started_at = back_at;
    let older = add(&txn, paid_for(whom)).await.expect("a run");
    let newer = add(&txn, newer).await.expect("a run");
    let person = OnePerson {
        before: Some(back_at),
        ..jane(&[whom], Some(PROJECT))
    };
    erase_all(&cx, &txn, &person).await.expect("erased");
    let older = find(&txn, older.id).await.expect("read").expect("the row");
    assert_eq!(left_of(&older), erased(whom));
    let kept = find(&txn, newer.id).await.expect("read");
    assert_eq!(kept, Some(newer), "it was made after they came back");
}

#[tokio::test]
async fn a_run_that_goes_on_for_an_erased_person_is_paid_and_ends_without_its_answer() {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let host = TestHost::new(database.app().await);
    let cx = host.context(&ToolboxModule);
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let whom = SystemIds.next();
    let person = jane(&[whom], None);
    let mut asked = paid_for(whom);
    asked.state = "working".to_owned();
    asked.result = None;
    asked.raw = None;
    asked.cost_usd = None;
    asked.held_usd = Some(0.05);
    asked.finished_at = None;
    asked.next_tools = json!(["epsilon.page-read"]);
    let txn = cx.txn(&scope).await.expect("a transaction");
    let asked = add(&txn, asked).await.expect("a run");
    let more = person_plan().erase_person(&cx, &txn, &person).await;
    assert_eq!(more.expect("marked"), Erasing::More);
    let waits = person_plan().erase_person(&cx, &txn, &person).await;
    assert!(waits.is_err(), "it is not gone while the service works");
    txn.commit().await.expect("kept");

    let mut missed = asked;
    let nothing = RunAnswer {
        outcome: Outcome::Nothing,
        ..found(json!({}), Some(0.02))
    };
    settle(&mut missed, Ok(nothing), TEST_NOW);
    let after = After::MoveOn {
        was_free: false,
        then: Then::Queue,
    };
    let ended = written_once(&cx, &missed, after).await.expect("written");
    assert_eq!(
        left_of(&ended),
        erased(whom),
        "it names the tool that was paid"
    );
    assert_eq!(host.jobs().len(), 0, "no other tool is asked");
    let told = host.events();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].data["state"], "erased");
    let txn = cx.txn(&scope).await.expect("a transaction");
    let done = person_plan().erase_person(&cx, &txn, &person).await;
    assert_eq!(done.expect("gone"), Erasing::Done);
}

struct Rows(Vec<Value>);

#[async_trait]
impl ExportSink for Rows {
    async fn row(&mut self, table: &TableName, row: Value) -> Result<(), PlanError> {
        assert_eq!(table, &RUNS);
        self.0.push(row);
        Ok(())
    }
}

#[tokio::test]
async fn the_runs_go_with_their_workspace() {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let host = TestHost::new(database.app().await);
    let cx = host.context(&ToolboxModule);
    let [acme, birch] = two_workspaces();
    for workspace in [&acme, &birch] {
        let txn = cx
            .txn(&TenantScope::for_workspace(workspace.id))
            .await
            .expect("a transaction");
        add(&txn, run()).await.expect("a run");
        txn.commit().await.expect("kept");
    }
    let plan = ToolboxModule.data_plan().expect("a plan");
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let mut rows = Rows(Vec::new());
    plan.export(&cx, &txn, acme.id, &mut rows)
        .await
        .expect("rows");
    assert_eq!(rows.0.len(), 1);
    assert_eq!(rows.0[0]["workspace_id"], json!(acme.id.uuid()));
    assert_eq!(rows.0[0]["tool"], "delta.page-read");
    let columns = rows.0[0].as_object().map_or(0, serde_json::Map::len);
    assert_eq!(columns, 38, "every column of the table");
    plan.relocate(&cx, &txn, acme.id, birch.id)
        .await
        .expect("moved");
    let mut moved = Rows(Vec::new());
    plan.export(&cx, &txn, birch.id, &mut moved)
        .await
        .expect("rows");
    assert_eq!(moved.0.len(), 2);
    plan.erase(&cx, &txn, birch.id).await.expect("erased");
    let mut left = Rows(Vec::new());
    plan.export(&cx, &txn, birch.id, &mut left)
        .await
        .expect("rows");
    assert_eq!(left.0.len(), 0);
    txn.commit().await.expect("kept");
}

#[tokio::test]
async fn a_run_moves_to_a_workspace_that_used_the_same_key() {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let host = TestHost::new(database.app().await);
    let cx = host.context(&ToolboxModule);
    let [acme, birch] = two_workspaces();
    let mut ids = Vec::new();
    for workspace in [&acme, &birch] {
        let scope = TenantScope::for_workspace(workspace.id);
        let txn = cx.txn(&scope).await.expect("a transaction");
        let mut paid = asked_for();
        paid.cost_usd = Some(0.02);
        ids.push(paid.id);
        add(&txn, paid).await.expect("a run");
        txn.commit().await.expect("kept");
    }
    let plan = ToolboxModule.data_plan().expect("a plan");
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    let moved = plan.relocate(&cx, &txn, acme.id, birch.id).await;
    moved.expect("moved");
    txn.commit().await.expect("kept");
    let scope = TenantScope::for_workspace(birch.id);
    let txn = cx.txn(&scope).await.expect("a transaction");
    let first = by_key(&txn, Some("people:search:1")).await.expect("read");
    let first = first.expect("the run that was there");
    assert_eq!(first.id, ids[1], "the key names the run it named before");
    let moved = find(&txn, ids[0]).await.expect("read");
    let moved = moved.expect("the run that moved");
    assert_eq!(moved.cost_usd, Some(0.02), "what it cost is kept");
}

/// A run whose first tool found nothing, with two more to ask.
fn after_a_miss() -> Model {
    let mut ended = run();
    "nothing".clone_into(&mut ended.state);
    ended.cost_usd = Some(0.0);
    ended.calls = 1;
    ended.next_tools = json!(["gone.page-read", "epsilon.page-read"]);
    ended
}

fn present(run: &Model) -> (&str, &str, &str) {
    (&run.tool, &run.service, &run.state)
}

fn why(code: &'static str, sentence: &str) -> CallError {
    CallError::permanent(code, "a test").person(sentence)
}

#[test]
fn a_run_of_a_job_passes_over_what_it_cannot_ask_and_keeps_what_each_tool_cost() {
    let gone = why("not_found", "The tool is not in the catalog any more.");
    let dear = why(
        "above_highest_price",
        "It would pass the highest price of the run.",
    );
    let mut run = after_a_miss();
    assert!(move_on(&mut run, false));
    let left = json!({ "tool": "delta.page-read", "state": "nothing", "costUsd": 0.0, "calls": 1 });
    assert_eq!(run.tried, json!([left]));
    assert_eq!(present(&run), ("gone.page-read", "gone", "working"));
    assert!(pass_over(&mut run, &gone, TEST_NOW));
    assert_eq!(present(&run), ("epsilon.page-read", "epsilon", "working"));
    assert_eq!(run.next_tools, json!([]));

    assert!(!pass_over(&mut run, &dear, TEST_NOW), "none is left");
    let passed = json!([
        { "tool": "gone.page-read", "state": "skipped", "reason": "The tool is not in the catalog any more.", "calls": 0 },
        { "tool": "epsilon.page-read", "state": "skipped", "reason": "It would pass the highest price of the run.", "calls": 0 }
    ]);
    assert_eq!(run.tried, passed);
    let last = ("delta.page-read", "delta", "nothing");
    assert_eq!(present(&run), last, "it ends as the last tool it asked");
    assert_eq!(run.finished_at, Some(TEST_NOW));

    let mut never_asked = self::run();
    assert!(!pass_over(&mut never_asked, &dear, TEST_NOW));
    let ended = (
        never_asked.state.as_str(),
        never_asked.error_code.as_deref(),
    );
    assert_eq!(ended, ("failed", Some("above_highest_price")));
}

#[test]
fn a_run_goes_on_only_where_the_service_took_nothing_or_the_call_was_free() {
    let after = |code: &'static str| {
        let mut run = after_a_miss();
        fail(&mut run, &CallError::permanent(code, "a test"), TEST_NOW);
        run
    };
    let nothing_taken = ["busy", "not_reached", "too_many_requests", "work_failed"];
    for code in nothing_taken {
        assert!(move_on(&mut after(code), false), "{code}");
    }
    let unknown = [
        "outcome_unknown",
        "answer_lost",
        "broken_answer",
        "too_long",
    ];
    for code in unknown {
        assert!(!move_on(&mut after(code), false), "{code}");
        assert!(move_on(&mut after(code), true), "{code}, and it was free");
    }
    assert!(!move_on(&mut after("a_code_nobody_knows"), false));
    for code in [INPUT_REFUSED, "stopped", "over_budget"] {
        let mut run = after(code);
        assert!(!move_on(&mut run, true), "{code}");
        assert_eq!(run.next_tools, json!([]));
    }
}

fn found(job: Value, usd: Option<f64>) -> RunAnswer {
    RunAnswer {
        outcome: Outcome::Found(Found {
            job: Some(job),
            rows: None,
            total: None,
            next: None,
            raw: None,
        }),
        cost: Cost {
            usd,
            ..Cost::unknown()
        },
        calls: 1,
    }
}

#[test]
fn neither_a_field_that_is_left_out_nor_what_the_service_sent_is_kept() {
    let reviews = json!([{ "title": "Fine", "author": "Ines Example" }, { "title": "Good" }]);
    let mut answer = found(reviews, Some(0.02));
    if let Outcome::Found(found) = &mut answer.outcome {
        found.raw = Some(json!({ "reviews": [{ "by": "Ines Example" }] }));
    }
    let mut whole = Model {
        key: "own".to_owned(),
        ..asked_for()
    };
    let mut cut = Model {
        not_kept: json!(["author"]),
        ..whole.clone()
    };
    settle(&mut whole, Ok(answer.clone()), TEST_NOW);
    assert!(whole.raw.is_some(), "the workspace has a key of its own");
    settle(&mut cut, Ok(answer), TEST_NOW);
    let titles = json!([{ "title": "Fine" }, { "title": "Good" }]);
    assert_eq!((&cut.result, &cut.raw), (&Some(titles), &None));
    let row = run_row(&cut).expect("a row").to_string();
    assert!(!row.contains("Ines"), "{row}");
}

#[test]
fn an_answer_that_does_not_say_its_price_counts_as_the_most_it_could_cost() {
    let mut asked = run();
    asked.held_usd = Some(0.05);
    let mut said = asked.clone();
    settle(&mut said, Ok(found(json!({}), Some(0.01))), TEST_NOW);
    assert_eq!(said.cost_usd, Some(0.01));
    settle(&mut asked, Ok(found(json!({}), None)), TEST_NOW);
    assert_eq!(asked.cost_usd, Some(0.05));
}

#[tokio::test]
async fn an_answer_with_a_character_the_database_refuses_is_kept() {
    let database = TestDatabase::migrated(ToolboxModule.migrations()).await;
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let db = database.app().await;
    let txn = db.tenant_txn(&scope).await.expect("a transaction");
    let mut paid = add(&txn, run()).await.expect("written");
    let answer = json!({ "na\0me": ["Ro\0e", { "deep": "\0" }], "rows": 2 });
    settle(&mut paid, Ok(found(answer, Some(0.01))), TEST_NOW);
    let kept = save(&txn, paid).await.expect("written");
    let kept = kept.expect("the run").result;
    assert_eq!(
        kept,
        Some(json!({ "name": ["Roe", { "deep": "" }], "rows": 2 }))
    );
}
