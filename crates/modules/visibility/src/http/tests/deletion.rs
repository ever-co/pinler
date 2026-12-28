// SPDX-License-Identifier: Apache-2.0
//! Taking the answers of a project out as a file, and deleting what it tracked: all of it goes, the month still counts
//! what it cost, and the project starts again with its brand.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use ever_pinler_answer_engine_api::{
    AnswerEngine, Asked, Collected, Question, QuestionPlan, Routes, Ticket,
};
use ever_pinler_answer_history_api::StoredAnswer;
use ever_pinler_auth::Grants;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Failure, Nothing};
use ever_pinler_core::id::{KeyId, PersonId};
use ever_pinler_core::moment;
use ever_pinler_core::principal::{Caller, Person, Principal, Role};
use ever_pinler_events::Actor;
use ever_pinler_jobs::JobHandler as _;
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use ever_pinler_workspaces_api::KeyScope;
use sea_orm::entity::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};
use tokio::sync::Notify;

use super::imports::ninety_days_imported;
use super::sampling::{Answering, choice, job};
use super::{Server, server_with_engine, the_brand};
use crate::VisibilityModule;
use crate::deleting::{DELETE, DeleteTracking};
use crate::domain::caps::day_of;
use crate::store::budget::budget;
use crate::tables::answers::{answer, answer_extra, answer_search, citation, page, slot};
use crate::tables::days::{day_company, day_domain, day_pair, day_read, day_search};
use crate::tables::judged::{claim, name_seen, verdict};
use crate::tables::setup::{company, engine, market, persona, prompt, prompt_tag};
use crate::tables::weeks::{week_company, week_pair, week_read};
use crate::tables::work::{deletion, import, model_call, opportunity, rebuild};

/// Any budget: a ceiling of a thousand dollars and a plan of a thousand prompts.
const CEILING: Option<u64> = Some(1_000_000_000);
const PROMPTS: u32 = 1_000;
/// What a question to `test-model` costs, in millionths of a US dollar.
const PRICE: u64 = 10_000;

impl Server {
    pub(super) async fn delete(&self, confirm: &str) -> (StatusCode, Value) {
        let path = format!("?confirm={confirm}");
        self.send(&self.owner, Method::DELETE, &path, None).await
    }

    /// Runs the queued deletion to its end.
    pub(super) async fn deleted_to_the_end(&self) {
        let queued = self.queued(DELETE.as_str());
        let cx = self.host.context(&VisibilityModule);
        let ran = DeleteTracking.run(&cx, &job(DELETE, queued[0])).await;
        ran.expect("the deletion ran to its end");
    }

    /// What this month cost and how many samples were asked today, as the ceilings count them.
    pub(super) async fn counted(&self) -> (u64, u64) {
        self.counted_at(TEST_NOW).await
    }

    /// The same for the month and the day of `now`.
    async fn counted_at(&self, now: OffsetDateTime) -> (u64, u64) {
        let txn = self.txn().await;
        let budget = budget(&txn, CEILING, PROMPTS, now).await;
        let budget = budget.expect("the budget");
        (budget.spent_micros, budget.asked_today)
    }

    /// The rows of each table that a deletion empties, for this project.
    async fn tracked_rows(&self) -> BTreeMap<&'static str, u64> {
        let txn = self.txn().await;
        let conn = txn.conn();
        let mut rows = BTreeMap::new();
        macro_rules! count {
            ($($table:ident),+) => {
                $(rows.insert(
                    stringify!($table),
                    $table::Entity::find()
                        .filter($table::Column::ProjectId.eq(self.project))
                        .count(conn)
                        .await
                        .expect("a count"),
                );)+
            };
        }
        count!(
            prompt,
            prompt_tag,
            slot,
            answer,
            answer_search,
            answer_extra,
            citation,
            page,
            verdict,
            claim,
            day_pair,
            day_company,
            day_read,
            day_domain,
            day_search,
            week_pair,
            week_company,
            week_read,
            name_seen,
            rebuild,
            opportunity,
            import
        );
        rows
    }
}

/// An answer engine that waits with each answer until it is told to give it.
pub(super) struct Slowly {
    engine: Arc<Answering>,
    pub(super) asked: Notify,
    answer: Notify,
}

impl Slowly {
    pub(super) fn new(engine: Arc<Answering>) -> Arc<Self> {
        Arc::new(Self {
            engine,
            asked: Notify::new(),
            answer: Notify::new(),
        })
    }
}

#[async_trait]
impl AnswerEngine for Slowly {
    async fn routes(&self, call: &Call, nothing: Nothing) -> Answer<Routes> {
        self.engine.routes(call, nothing).await
    }

    async fn plan(&self, call: &Call, question: Question) -> Answer<QuestionPlan> {
        self.engine.plan(call, question).await
    }

    async fn ask(&self, call: &Call, question: Question) -> Answer<Asked> {
        self.asked.notify_one();
        self.answer.notified().await;
        self.engine.ask(call, question).await
    }

    async fn collect(&self, call: &Call, ticket: Ticket) -> Answer<Collected> {
        self.engine.collect(call, ticket).await
    }

    async fn configured(&self, call: &Call, nothing: Nothing) -> Answer<bool> {
        self.engine.configured(call, nothing).await
    }
}

#[tokio::test]
async fn a_deletion_takes_all_that_was_tracked_and_the_month_still_counts_it() {
    let server = server_with_engine(Answering::new(false)).await;
    server.brand_company(the_brand()).await;
    server
        .choose(&[
            choice("test-model", 1, true),
            choice("test-search", 1, true),
        ])
        .await;
    server.run_and_answer().await;
    server.turn("pause").await;
    let before = server.counted().await;
    assert!(before.0 > 0 && before.1 >= 2, "{before:?}");
    let (_, spend) = server.spend(None).await;
    let held = server.read_status().await["held"].clone();
    assert!(held["answers"].as_u64() >= Some(3), "{held}");

    for wrong in ["", "acme", "other.example.com"] {
        let (status, refused) = server.delete(wrong).await;
        assert_eq!(
            (status, refused["code"].as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some("not_confirmed")),
            "{wrong}: {refused}"
        );
    }
    let [_, other] = two_workspaces();
    let (status, _) = server
        .send(
            &operator_of(&other),
            Method::DELETE,
            "?confirm=acme.example.com",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "a project of its own only");
    assert!(
        server.tracked_rows().await["answer"] > 0,
        "nothing is gone yet"
    );

    let (status, started) = server.delete("https://ACME.example.com/").await;
    assert_eq!(status, StatusCode::ACCEPTED, "{started}");
    let since = json!(moment::text(TEST_NOW).unwrap_or_default());
    assert_eq!(
        started,
        json!({ "startedAt": since, "prompts": held["prompts"], "answers": held["answers"] })
    );
    let read = server.read_status().await;
    assert_eq!(read["deletion"], started, "the status says it runs");
    assert_eq!(read["pausedAt"], Value::Null, "the pause went with it");
    let (_, again) = server.delete("acme.example.com").await;
    assert_eq!(again, started, "asked again, the same deletion goes on");
    let engines = server.slots_of(server.engine_id("test-model").await).await;
    assert!(
        !engines.is_empty(),
        "the rows go in the job, not in the request"
    );
    assert!(
        !server.plan_turn().await,
        "no engine is on, so nothing is planned"
    );

    // A page that is read while the deletion waits is newer than the deletion.
    server.host.clock().advance(time::Duration::minutes(1));
    server.read_every_page().await;
    server.notes_name("maple desk", day_of(TEST_NOW)).await;
    server.deleted_to_the_end().await;
    let left: Vec<_> = server
        .tracked_rows()
        .await
        .into_iter()
        .filter(|(_, rows)| *rows > 0)
        .collect();
    assert_eq!(left, [], "every tracked row is gone");
    let read = server.read_status().await;
    assert_eq!(read["deletion"], Value::Null);
    assert_eq!(read["held"], json!({ "prompts": 0, "answers": 0 }));
    assert_eq!(
        server.counted().await,
        before,
        "the ceilings count the same"
    );
    let (_, after) = server.spend(None).await;
    assert_eq!(after["rows"], json!([]));
    assert_eq!(after["deletedMicros"], spend["samplesMicros"]);
    assert_eq!(after["totalMicros"], spend["totalMicros"], "{after}");
}

#[tokio::test]
async fn a_project_starts_again_after_its_deletion_with_its_brand_and_markets() {
    let server = server_with_engine(Answering::new(false)).await;
    server.brand_company(the_brand()).await;
    server.choose(&[choice("test-model", 1, true)]).await;
    let kept = async || {
        let txn = server.txn().await;
        let conn = txn.conn();
        let count = "a count";
        (
            company::Entity::find().count(conn).await.expect(count),
            persona::Entity::find().count(conn).await.expect(count),
            market::Entity::find().count(conn).await.expect(count),
            model_call::Entity::find().count(conn).await.expect(count),
        )
    };
    let before = kept().await;
    let (status, _) = server.delete("acme.example.com").await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let lines = json!({ "lines": "Which salon apps take deposits?" });
    server.host.clock().advance(Duration::seconds(1));
    let (status, pasted) = server
        .send(&server.owner, Method::POST, "/prompts/paste", Some(lines))
        .await;
    assert_eq!(status, StatusCode::OK, "{pasted}");
    server.deleted_to_the_end().await;
    assert_eq!(kept().await, before, "the set-up and the ledger stay");
    let rows = server.tracked_rows().await;
    assert_eq!(rows["prompt"], 1, "a prompt added since stays: {rows:?}");
    server.choose(&[choice("test-model", 1, true)]).await;
    assert!(server.plan_turn().await, "the project is planned again");
    let ahead = server.slots_of(server.engine_id("test-model").await).await;
    assert!(!ahead.is_empty(), "its samples of the next day are planned");
}

#[tokio::test]
async fn an_answer_that_comes_back_after_the_deletion_is_not_kept() {
    let engine = Slowly::new(Answering::new(false));
    let server = server_with_engine(engine.clone()).await;
    server.choose(&[choice("test-model", 1, true)]).await;
    assert!(server.plan_turn().await, "the plan comes back");
    let asks = server.engine_id("test-model").await;
    let slot = server.slots_of(asks).await.remove(0);
    let before = server.counted().await;
    let deletes = async {
        engine.asked.notified().await;
        let (status, _) = server.delete("acme.example.com").await;
        assert_eq!(status, StatusCode::ACCEPTED);
        server.deleted_to_the_end().await;
        engine.answer.notify_one();
    };
    let (asked, ()) = tokio::join!(server.sample(slot.id), deletes);
    asked.expect("the job ends without an error");
    let rows = server.tracked_rows().await;
    assert_eq!((rows["slot"], rows["answer"]), (0, 0));
    assert_eq!(
        server.counted().await,
        (before.0 + PRICE, before.1 + 1),
        "the question went out, so it still counts"
    );
}

/// Deletes the project while a question to `route` is out, `passed` after it went out, and lets the engine answer it or
/// fail. Gives what the month of the deletion counts more than before.
async fn deleted_while_out(route: &str, failure: Option<Failure>, passed: Duration) -> u64 {
    let answering = Answering::new(false);
    answering.fail_with(failure);
    let engine = Slowly::new(answering);
    let server = server_with_engine(engine.clone()).await;
    server.choose(&[choice(route, 1, true)]).await;
    assert!(server.plan_turn().await, "the plan comes back");
    let slot = server
        .slots_of(server.engine_id(route).await)
        .await
        .remove(0);
    let before = server.counted_at(TEST_NOW + passed).await.0;
    let deletes = async {
        engine.asked.notified().await;
        server.host.clock().advance(passed);
        let (status, _) = server.delete("acme.example.com").await;
        assert_eq!(status, StatusCode::ACCEPTED);
        server.deleted_to_the_end().await;
        engine.answer.notify_one();
    };
    let (asked, ()) = tokio::join!(server.sample(slot.id), deletes);
    asked.expect("the job ends without an error");
    server.counted_at(TEST_NOW + passed).await.0 - before
}

#[tokio::test]
async fn a_deletion_counts_what_a_question_that_was_out_cost_in_the_end() {
    let soon = Duration::minutes(1);
    let next_month = Duration::days(30);
    for (route, failure, passed, cost, why) in [
        (
            "test-search",
            None,
            soon,
            18_000,
            "what the supplier reported, not the 20,000 expected",
        ),
        ("test-model", Some(Failure::Retry), soon, 0, "turned away"),
        (
            "test-model",
            Some(Failure::Permanent),
            soon,
            PRICE,
            "its answer was lost, so it may have been charged",
        ),
        (
            "test-model",
            None,
            next_month,
            PRICE,
            "answered in the month of the deletion",
        ),
        (
            "test-model",
            Some(Failure::Retry),
            next_month,
            0,
            "turned away in the month of the deletion",
        ),
    ] {
        let counted = deleted_while_out(route, failure, passed).await;
        assert_eq!(counted, cost, "{route}, {why}");
    }
}

/// Who reaches a route that is an owner's alone, each with the status it answers them.
pub(super) async fn reached_by(
    server: &Server,
    request: impl Fn() -> Request<Body>,
) -> Vec<(&'static str, u16)> {
    let [acme, _] = two_workspaces();
    let person = |role| Person {
        id: PersonId(Uuid::from_u128(5)),
        own_workspace: acme.id,
        role,
    };
    let as_caller = |caller| Principal {
        workspace: acme.clone(),
        caller,
    };
    let key = |scope: KeyScope| {
        as_caller(Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(7)),
            scopes: BTreeSet::from([scope.name()]),
        })
    };
    let visitor = as_caller(Caller::Visitor {
        person: person(Role::Owner),
        expires_at: None,
    });
    let callers = [
        ("a viewer", as_caller(Caller::Account(person(Role::Viewer)))),
        (
            "an editor",
            as_caller(Caller::Account(person(Role::Editor))),
        ),
        ("a key that starts research", key(KeyScope::Research)),
        ("a key that reads", key(KeyScope::Read)),
        ("a visitor without an account", visitor),
        ("an owner", as_caller(Caller::Account(person(Role::Owner)))),
    ];
    let mut reached = Vec::new();
    for (who, caller) in callers {
        let grants = Grants::new(KeyScope::declared(), Vec::new());
        let answer = server
            .host
            .send_guarded(&VisibilityModule, grants, Some(&caller), request())
            .await;
        reached.push((who, answer.status().as_u16()));
    }
    reached
}

/// Only the owner is let in.
pub(super) fn an_owner_alone(answered: u16) -> Vec<(&'static str, u16)> {
    let refused = [
        "a viewer",
        "an editor",
        "a key that starts research",
        "a key that reads",
        "a visitor without an account",
    ];
    let refused = refused.into_iter().map(|who| (who, 403));
    refused.chain([("an owner", answered)]).collect()
}

/// Checks that an operation is not in the demo and that no agent has a tool for it. The public demo is a flag of the
/// installation, which the guard of the test host does not raise.
pub(super) fn has_no_tool_and_no_demo(path: &str, method: &str) {
    let (_, document, _) = crate::http::router().into_parts();
    let document = serde_json::to_value(document).expect("the document");
    let operation = &document["paths"][path][method];
    let policy = &operation[ever_pinler_http::POLICY_EXTENSION];
    let sentence = policy["access"]["demo_unavailable"].as_str();
    assert!(
        sentence.is_some_and(|text| text.starts_with("The demo keeps")),
        "{policy}"
    );
    let tool = &operation[ever_pinler_http::TOOL_EXTENSION];
    assert!(tool["exempt"]["reason"].is_string(), "{tool}");
}

#[tokio::test]
async fn only_an_owner_deletes_what_a_project_tracked_and_no_agent_demo_or_key_does() {
    let server = server_with_engine(Answering::new(false)).await;
    let path = format!(
        "/v1/projects/{}/visibility?confirm=acme.example.com",
        server.project
    );
    let request = || {
        let request = Request::delete(&path).body(Body::empty());
        request.expect("a request")
    };
    assert_eq!(reached_by(&server, request).await, an_owner_alone(202));
    has_no_tool_and_no_demo("/v1/projects/{id}/visibility", "delete");
}

#[tokio::test]
async fn two_requests_at_once_start_one_deletion_and_one_audit_entry() {
    let (_, server, _) = ninety_days_imported().await;
    let held = server.read_status().await["held"].clone();
    let (one, other) = tokio::join!(
        server.delete("acme.example.com"),
        server.delete("acme.example.com")
    );
    assert_eq!(
        (one.0, other.0),
        (StatusCode::ACCEPTED, StatusCode::ACCEPTED)
    );
    assert_eq!(one.1, other.1, "the same deletion");
    let txn = server.txn().await;
    let rows = deletion::Entity::find().count(txn.conn()).await;
    assert_eq!(rows.expect("a count"), 1);
    let entries = server.host.audit();
    let [entry] = entries.as_slice() else {
        panic!("one entry: {entries:?}");
    };
    assert_eq!(entry.entry_type.as_str(), "visibility.tracking.deleted");
    assert_eq!(entry.record, Some(server.project));
    assert_eq!(entry.actor, Actor::of(&server.owner));
    let details = json!({ "prompts": held["prompts"], "answers": held["answers"], "imports": 1 });
    assert_eq!(Value::Object(entry.details.clone()), details);
}

#[tokio::test]
async fn an_export_during_a_deletion_is_refused_instead_of_ending_short() {
    let (_, server, _) = ninety_days_imported().await;
    let page = async || {
        server
            .send(&server.owner, Method::GET, "/export?limit=70", None)
            .await
    };
    assert_eq!(page().await.0, StatusCode::OK);
    let (status, _) = server.delete("acme.example.com").await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (status, refused) = page().await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (StatusCode::CONFLICT, Some("deletion_runs")),
        "{refused}"
    );
    server.deleted_to_the_end().await;
    let (status, empty) = page().await;
    assert_eq!((status, &empty["lines"]), (StatusCode::OK, &json!([])));
}

/// A line of the export as an install that imports it reads it.
#[derive(Deserialize)]
struct Line {
    project: Uuid,
    #[serde(flatten)]
    answer: StoredAnswer,
}

#[tokio::test]
async fn an_export_holds_every_answer_as_a_source_of_stored_answers_gives_it() {
    let (source, server, _) = ninety_days_imported().await;
    let held = server.read_status().await["held"]["answers"].as_u64();
    let mut lines: Vec<String> = Vec::new();
    let (mut cursor, mut pages) = (String::new(), 0);
    loop {
        let path = format!("/export?limit=70{cursor}");
        let (status, page) = server.send(&server.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        let found = page["lines"].as_array().cloned().unwrap_or_default();
        lines.extend(
            found
                .iter()
                .filter_map(|line| line.as_str().map(str::to_owned)),
        );
        pages += 1;
        let Some(next) = page["next"].as_str() else {
            break;
        };
        cursor = format!("&cursor={next}");
    }
    assert_eq!(pages, 3);
    assert_eq!(u64::try_from(lines.len()).ok(), held, "each answer once");
    let read: Vec<Line> = lines
        .iter()
        .map(|line| serde_json::from_str(line).expect("a stored answer"))
        .collect();
    assert!(read.iter().all(|line| line.project == server.project));
    assert!(
        read.windows(2)
            .all(|pair| pair[0].answer.asked_at <= pair[1].answer.asked_at),
        "the earliest first"
    );
    for given in source.kept() {
        let found = read.iter().find(|line| {
            line.answer.asked_at == given.asked_at && line.answer.engine == given.engine
        });
        let found = &found.expect("the imported answer").answer;
        assert_eq!(found.answer, given.answer);
        assert_eq!(found.kind, given.kind);
        assert_eq!(found.market, given.market);
        assert_eq!(found.received_at, given.received_at);
        assert_eq!(found.prompt.to_lowercase(), given.prompt.to_lowercase());
    }
    let judged = lines.iter().find(|line| line.contains("\"verdicts\":"));
    let judged: Value = serde_json::from_str(judged.expect("a judged answer")).expect("json");
    let ruling = &judged["verdicts"][0];
    assert!(
        ruling["company"].is_string() && ruling["state"].is_string(),
        "{ruling}"
    );

    for (query, code) in [
        ("cursor=yesterday", "invalid_cursor"),
        ("cursor=12.not-an-id", "invalid_cursor"),
        ("limit=0", "invalid_limit"),
        ("limit=501", "invalid_limit"),
    ] {
        let path = format!("/export?{query}");
        let (status, refused) = server.send(&server.owner, Method::GET, &path, None).await;
        assert_eq!(
            (status, refused["code"].as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some(code)),
            "{query}: {refused}"
        );
    }
}

#[tokio::test]
async fn a_deletion_ends_the_imports_and_the_engines_only_they_named() {
    let (_, server, import) = ninety_days_imported().await;
    let (status, started) = server.delete("acme.example.com").await;
    assert_eq!(status, StatusCode::ACCEPTED, "{started}");
    assert!(started["answers"].as_u64() >= Some(180), "{started}");
    assert!(
        !server.import_goes_on(import).await,
        "its source is not read again"
    );
    server.deleted_to_the_end().await;
    let txn = server.txn().await;
    let engines = engine::Entity::find()
        .filter(engine::Column::Imported.eq(true))
        .count(txn.conn())
        .await;
    assert_eq!(engines.expect("engines"), 0);
    let ended = deletion::Entity::find().one(txn.conn()).await;
    let ended = ended.expect("the deletion").expect("its row stays");
    assert_eq!(ended.ended_at, Some(TEST_NOW));
    assert_eq!(server.tracked_rows().await["answer"], 0);
}
