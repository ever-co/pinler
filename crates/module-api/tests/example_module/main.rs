// SPDX-License-Identifier: Apache-2.0
//! A whole module running against a database: a request adds a word, the event of it queues a job, the job measures the
//! word, and the data plan takes it out again.
#![expect(
    clippy::expect_used,
    unreachable_pub,
    reason = "a test stops where it fails, and nobody links to it"
)]

mod store;
mod words;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Call, Contract, Nothing};
use ever_pinler_core::id::{CallId, ContactId, IdGenerator, PersonId, SystemIds};
use ever_pinler_core::name::{EventType, TableName, TurnKind};
use ever_pinler_core::principal::{Principal, WorkspaceKind};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Probe, TestDatabase};
use ever_pinler_db::{TENANT_SETTING, TenantTxn};
use ever_pinler_events::{Audience, Event};
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{
    EraseState, ExportSink, Module, ModuleContext, ModuleErase, OnePerson, OpenPage, PlanError,
    module_problems,
};
use ever_pinler_plugin_api::Version;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use ever_pinler_turns_api::OpenTurn;
use schemars::JsonSchema;
use sea_orm::ConnectionTrait;
use sea_orm::sea_query::{Alias, Func, Query};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::words::{Words, WordsModule};

/// The operator of each of the two workspaces that are in the database of a test.
fn operators() -> [Principal; 2] {
    two_workspaces().map(|workspace| operator_of(&workspace))
}

async fn database() -> TestDatabase {
    TestDatabase::migrated(WordsModule.migrations()).await
}

async fn host(database: &TestDatabase) -> TestHost {
    TestHost::new(database.app().await)
}

/// Sends a request as this caller.
async fn send(host: &TestHost, caller: &Principal, body: Option<Value>) -> (StatusCode, Value) {
    let request = match body {
        Some(body) => Request::post("/v1/words")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())),
        None => Request::get("/v1/words").body(Body::empty()),
    };
    let request = request.expect("a request");
    let answer = host.send(&WordsModule, Some(caller), request).await;
    let status = answer.status();
    let bytes = to_bytes(answer.into_body(), 10_000).await.expect("a body");
    (status, serde_json::from_slice(&bytes).expect("json"))
}

#[test]
fn the_module_fits_together() {
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    assert_eq!(
        module_problems(&WordsModule, &platform),
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn a_word_is_kept_announced_and_measured() {
    let database = database().await;
    let host = host(&database).await;
    let cx = host.context(&WordsModule);
    let [acme, other] = operators();

    let (status, refused) = send(&host, &acme, Some(json!({ "text": " " }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(refused["message"], "Enter a word.");

    let (status, word) = send(&host, &acme, Some(json!({ "text": "hello" }))).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(word["length"], Value::Null);
    assert_eq!(host.audit().len(), 1);

    let event = host.events().remove(0);
    assert_eq!(event.workspace, Some(acme.workspace.id));
    let consumer = WordsModule.consumers().remove(0);
    consumer.handler.handle(&cx, &event).await.expect("a job");

    let job = host.jobs().remove(0);
    let declared = WordsModule.jobs().remove(0);
    assert_eq!(declared.kind, job.kind);
    declared.handler.run(&cx, &job).await.expect("measured");

    let (_, words) = send(&host, &acme, None).await;
    assert_eq!(words[0]["length"], 5);
    let (_, nothing) = send(&host, &other, None).await;
    assert_eq!(nothing, json!([]));

    let service = host.service::<dyn Words>(&WordsModule);
    let remote = <dyn Words as Contract>::remote(<dyn Words as Contract>::endpoint(service));
    let call = Call::new(CallId::new(&SystemIds), OffsetDateTime::UNIX_EPOCH)
        .in_workspace(acme.workspace.id, WorkspaceKind::Team);
    let counted = remote.count(&call, Nothing {}).await.expect("a number");
    assert_eq!(counted.words, 1);
}

struct Rows(Vec<Value>);

#[async_trait]
impl ExportSink for Rows {
    async fn row(&mut self, _: &TableName, row: Value) -> Result<(), PlanError> {
        self.0.push(row);
        Ok(())
    }
}

#[tokio::test]
async fn the_data_of_a_workspace_is_exported_moved_and_erased() {
    let database = database().await;
    let host = host(&database).await;
    let cx = host.context(&WordsModule);
    let [visitor, account] = operators();
    send(&host, &visitor, Some(json!({ "text": "pin" }))).await;

    let plan = WordsModule.data_plan().expect("a plan");
    let (from, to) = (visitor.workspace.id, account.workspace.id);
    let txn = database.owner().await.txn().await.expect("a transaction");
    let mut rows = Rows(Vec::new());
    plan.export(&cx, &txn, from, &mut rows).await.expect("rows");
    assert_eq!(rows.0[0]["text"], "pin");
    plan.relocate(&cx, &txn, from, to).await.expect("moved");
    txn.commit().await.expect("kept");
    assert_eq!(send(&host, &visitor, None).await.1, json!([]));
    assert_eq!(send(&host, &account, None).await.1[0]["text"], "pin");

    let txn = database.owner().await.txn().await.expect("a transaction");
    plan.erase(&cx, &txn, to).await.expect("erased");
    txn.commit().await.expect("kept");
    assert_eq!(send(&host, &account, None).await.1, json!([]));
}

/// The host of a list that shows what waits in the words, and the three words of Acme.
async fn list_beside_words(database: &TestDatabase) -> ModuleContext {
    let host = host(database).await.beside(WordsModule);
    let [acme, _] = operators();
    for text in ["ash", "birch", "cedar"] {
        send(&host, &acme, Some(json!({ "text": text }))).await;
    }
    host.context(&WordsModule)
}

const UNMEASURED: TurnKind = TurnKind::from_static("words.unmeasured");

fn page_after(after: Option<Uuid>) -> OpenPage {
    OpenPage {
        project: ProjectId(Uuid::nil()),
        after,
        limit: 2,
    }
}

#[tokio::test]
async fn the_words_that_wait_are_found_page_by_page() {
    let database = database().await;
    let cx = list_beside_words(&database).await;
    let [acme, other] = operators();
    let txn = cx
        .txn(&TenantScope::of(&acme))
        .await
        .expect("a transaction");
    let mut found: Vec<OpenTurn> = Vec::new();
    loop {
        let page = page_after(found.last().map(|one| one.record.id));
        let rows = cx.waiting().page(&txn, &UNMEASURED, &page).await;
        let rows = rows.expect("a page");
        if rows.is_empty() {
            break;
        }
        found.extend(rows);
    }
    assert_eq!(found.len(), 3, "each once");
    let form = WordsModule.turns().remove(0).form;
    for row in found {
        let checked = row.check(&form).expect("a row of this kind");
        checked.expect("sound values");
    }
    txn.rollback().await.expect("undone");

    let txn = cx
        .txn(&TenantScope::of(&other))
        .await
        .expect("a transaction");
    let theirs = cx
        .waiting()
        .page(&txn, &UNMEASURED, &page_after(None))
        .await;
    assert_eq!(theirs, Ok(Vec::new()), "nothing waits in the other one");
    let unknown = TurnKind::from_static("words.nobody-declared");
    let missing = cx.waiting().page(&txn, &unknown, &page_after(None)).await;
    assert_eq!(missing.expect_err("no such kind").problem.status, 503);
}

#[tokio::test]
async fn the_module_of_a_record_hears_what_happens_to_its_row() {
    let database = database().await;
    let cx = list_beside_words(&database).await;
    let [acme, _] = operators();
    let scope = TenantScope::of(&acme);
    let txn = cx.txn(&scope).await.expect("a transaction");
    let rows = cx
        .waiting()
        .page(&txn, &UNMEASURED, &page_after(None))
        .await;
    let record = rows.expect("a page").remove(0).record;
    let (by, mara) = (Actor::OperatorKey, PersonId(Uuid::from_u128(7)));
    let text = async || {
        let word = store::one(&txn, record.id).await.expect("a row");
        word.expect("the word").text
    };

    let past = cx.now();
    let refused = cx
        .waiting()
        .later(&txn, &UNMEASURED, &record, past, &by)
        .await;
    let refused = refused.expect_err("its own refusal");
    assert_eq!(refused.problem.message, "Choose a day that comes.");
    let tomorrow = past + Duration::DAY;
    let later = cx
        .waiting()
        .later(&txn, &UNMEASURED, &record, tomorrow, &by)
        .await;
    later.expect("heard");
    assert_eq!(text().await, "later");
    let given = cx
        .waiting()
        .give(&txn, &UNMEASURED, &record, Some(mara), &by)
        .await;
    given.expect("heard");
    assert_eq!(text().await, "given");
}

#[tokio::test]
async fn no_workspace_sees_or_changes_the_words_of_another() {
    let database = database().await;
    let add = async |txn: &TenantTxn| {
        let added = store::add(txn, SystemIds.next(), "pin", OffsetDateTime::UNIX_EPOCH).await;
        added.map(drop)
    };
    let probe = Probe::start(&database, add).await.expect("no leak");
    let theirs = probe.ids_of_the_other(&words::ENTRIES).await;
    let theirs = theirs.expect("the word of the other one")[0];
    let list = probe.read("the words", store::list).await;
    list.expect("no leak");
    let count = probe.read("their number", store::count).await;
    count.expect("no leak");
    let measure = async |txn: &TenantTxn| store::measure(txn, theirs).await;
    let measured = probe.write("measure a word", measure).await;
    measured.expect("no leak");
}

/// An event this module never declared.
#[derive(Serialize, Deserialize, JsonSchema)]
struct Surprise {}

impl Event for Surprise {
    const TYPE: EventType = EventType::from_static("words.entry.lost.v1");
    const DESCRIPTION: &'static str = "Nobody expects it.";
    const AUDIENCES: &'static [Audience] = &[];

    fn record(&self) -> Option<Uuid> {
        None
    }
}

#[tokio::test]
async fn a_transaction_names_its_workspace_and_refuses_what_was_not_declared() {
    let database = database().await;
    let cx = host(&database).await.context(&WordsModule);
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = cx.txn(&scope).await.expect("a transaction");

    let setting = Func::cust("current_setting").arg(TENANT_SETTING);
    let ask = Query::select()
        .expr_as(setting, Alias::new("tenant"))
        .to_owned();
    let row = txn
        .conn()
        .query_one(&ask)
        .await
        .expect("a row")
        .expect("one");
    let tenant: String = row.try_get("", "tenant").expect("a text");
    assert_eq!(tenant, scope.workspace().to_string());

    let refused = cx.events().emit(&txn, &Surprise {}).await.expect_err("no");
    assert!(
        refused.to_string().contains("declares no event"),
        "{refused}"
    );
    txn.rollback().await.expect("undone");
}

#[tokio::test]
async fn whoever_keeps_the_people_orders_an_erase_and_asks_how_far_it_is() {
    let database = database().await;
    let host = host(&database).await;
    let cx = host.context(&WordsModule);
    let [acme, birch] = two_workspaces().map(|one| TenantScope::for_workspace(one.id));
    let person = OnePerson {
        ids: vec![ContactId(Uuid::from_u128(7))],
        project: None,
        before: None,
    };
    let txn = cx.txn(&acme).await.expect("a transaction");
    let order = cx.person_data().erase(&txn, person.clone()).await;
    let order = order.expect("an order");
    let [placed] = <[_; 1]>::try_from(host.erases()).expect("one order");
    assert_eq!((placed.id, placed.person), (order, person));

    let words = ModuleErase {
        module: "words".to_owned(),
        title: "Words".to_owned(),
        state: EraseState::Waits,
        look: None,
    };
    host.erases_are(vec![words.clone()]);
    let progress = cx.person_data().progress(&txn, order).await;
    let progress = progress.expect("an answer").expect("the order");
    assert_eq!(progress.modules, [words]);
    assert!(!progress.is_done());

    let theirs = cx.txn(&birch).await.expect("a transaction");
    let unknown = cx.person_data().progress(&theirs, order).await;
    assert_eq!(unknown, Ok(None), "the order of another workspace");
}
