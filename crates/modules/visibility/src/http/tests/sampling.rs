// SPDX-License-Identifier: Apache-2.0
//! The plan of the samples and the asking of each slot, on an engine of the test that answers from its routes: a new
//! engine answers at once, the samples of a pair lie a cycle apart, and every slot ends in its state.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

use axum::http::{Method, StatusCode};
use ever_pinler_answer_engine_api::{
    AnswerEngine, Asked, Collected, EngineAnswer, Link, Mode, Question, QuestionPlan, Routes,
    SearchesOffer, Ticket,
};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_core::id::{JobId, SystemIds};
use ever_pinler_core::name::JobKind;
use ever_pinler_jobs::{Job, JobError, JobHandler as _};
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::QueryOrder;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};

use super::{Server, server_with_engine};
use crate::VisibilityModule;
use crate::planning::{PLAN, PlanSamples};
use crate::sampling::{COLLECT, Collect, SAMPLE, Sample};
use crate::tables::answers::{answer, answer_extra, answer_search, citation, slot};
use crate::tables::kinds::{SkipReason, SlotState};
use crate::tables::setup::engine;
use crate::tables::work::rebuild;

/// The plugin id the test host gives what a test offers.
const PLUGIN: &str = "offered-by-the-test";

/// An engine plugin with the recorded routes. Each route answers in its own way, and every question is kept. A slow
/// question gets a ticket; its answer is not ready the first time it is collected, and is the next.
pub(super) struct Answering {
    routes: Routes,
    /// Every question fails in this way. With `Retry` the supplier is down, turns it away, and it may be asked again.
    failing: Mutex<Option<Failure>>,
    /// What every fast question gets instead, with no mark of a refusal.
    saying: Option<String>,
    /// The links every fast answer gives instead of its own.
    linking: Option<Vec<Link>>,
    asked: Mutex<Vec<Question>>,
    collected: Mutex<BTreeSet<String>>,
}

impl Answering {
    pub(super) fn new(failing: bool) -> Arc<Self> {
        Self::made(failing, None, None)
    }

    /// The same, answering every fast question with this text.
    pub(super) fn saying(text: &str) -> Arc<Self> {
        Self::made(false, Some(text.to_owned()), None)
    }

    /// The same, with these links in every fast answer.
    pub(super) fn linking(links: &Value) -> Arc<Self> {
        let links = serde_json::from_value(links.clone()).expect("links");
        Self::made(false, None, Some(links))
    }

    fn made(failing: bool, saying: Option<String>, linking: Option<Vec<Link>>) -> Arc<Self> {
        let routes = serde_json::from_str(include_str!("../../../fixtures/engine-routes.json"));
        Arc::new(Self {
            routes: routes.expect("the recorded routes"),
            failing: Mutex::new(failing.then_some(Failure::Retry)),
            saying,
            linking,
            asked: Mutex::new(Vec::new()),
            collected: Mutex::new(BTreeSet::new()),
        })
    }

    /// Brings the supplier down or up again.
    pub(super) fn set_failing(&self, failing: bool) {
        self.fail_with(failing.then_some(Failure::Retry));
    }

    /// Lets every question fail in this way from now on, or answers again.
    pub(super) fn fail_with(&self, failure: Option<Failure>) {
        *self.failing.lock().unwrap_or_else(PoisonError::into_inner) = failure;
    }

    pub(super) fn asked(&self) -> Vec<Question> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// The answer of each route: plain text, an answer with its searches, links and a sponsored block, and a refusal.
fn answer_of(route: &str) -> EngineAnswer {
    let answer = match route {
        "test-model" => json!({
            "text": "Acme Booking is a good choice for small salons.",
            "format": "plain",
            "searches": { "state": "not_offered" },
        }),
        "test-search" => json!({
            "text": "Try **Acme Booking** or Cedar.",
            "format": "markdown",
            "links": [
                { "url": "https://www.reviews.example.com/salon-apps?utm_source=engine", "title": "Salon apps" },
                { "url": "https://cedar.example.com/" },
                { "url": "https://reviews.example.com/salon-apps#:~:text=booking" },
                { "url": "http://reviews.example.com/salon-apps/" },
            ],
            "searches": { "state": "shown", "queries": ["best salon booking app", "salon booking app reviews"] },
            "sponsored": [{ "title": "Cedar Salon Suite", "url": "https://cedar.example.com/offer" }],
            "model_version": "test-search-2026-02",
            "reported_cost_micros": 18_000,
        }),
        _ => json!({
            "text": "I cannot recommend products.",
            "format": "plain",
            "searches": { "state": "hidden" },
            "refused": true,
            "default_place": true,
        }),
    };
    serde_json::from_value(answer).expect("an answer")
}

#[async_trait]
impl AnswerEngine for Answering {
    async fn routes(&self, _: &Call, _: Nothing) -> Answer<Routes> {
        Ok(self.routes.clone())
    }

    async fn plan(&self, _: &Call, question: Question) -> Answer<QuestionPlan> {
        let route = self.routes.find(&question.engine);
        let route = route.ok_or_else(|| CallError::permanent("unknown_engine", "no such route"))?;
        let price = route.price_in(question.mode);
        Ok(QuestionPlan {
            price_micros: price.unwrap_or(route.price.fast_micros),
            seconds: 5,
            default_place: !route.places.reaches(&question.market.country),
        })
    }

    async fn ask(&self, _: &Call, question: Question) -> Answer<Asked> {
        let route = question.engine.clone();
        let mode = question.mode;
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.push(question);
        let failing = *self.failing.lock().unwrap_or_else(PoisonError::into_inner);
        match failing {
            Some(Failure::Retry) => {
                return Err(CallError::retry("unavailable", "the supplier is down"));
            }
            Some(Failure::Permanent) => {
                return Err(CallError::permanent("no_answer", "the connection was lost"));
            }
            Some(Failure::Halt) => {
                return Err(CallError::halt("account_refused", "the key is not valid"));
            }
            None => {}
        }
        if mode == Mode::Slow {
            return Ok(Asked::Queued {
                ticket: format!("{route}-{}", asked.len()),
                wait_seconds: 600,
            });
        }
        let mut answer = match &self.saying {
            Some(text) => EngineAnswer::plain(text, SearchesOffer::NotOffered),
            None => answer_of(&route),
        };
        if let Some(links) = &self.linking {
            answer.links.clone_from(links);
        }
        Ok(Asked::Answered { answer })
    }

    async fn collect(&self, _: &Call, ticket: Ticket) -> Answer<Collected> {
        let mut collected = self
            .collected
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if collected.insert(ticket.ticket) {
            return Ok(Collected::NotReady { wait_seconds: 300 });
        }
        Ok(Collected::Ready {
            answer: answer_of(&ticket.engine),
        })
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }
}

pub(super) fn choice(route: &str, samples: u32, enabled: bool) -> Value {
    json!({ "plugin": PLUGIN, "route": route, "samplesPerDay": samples, "enabled": enabled })
}

impl Server {
    pub(super) async fn choose(&self, engines: &[Value]) {
        let body = json!({ "engines": engines });
        let (status, saved) = self
            .send(&self.owner, Method::PUT, "/engines", Some(body))
            .await;
        assert_eq!(status, StatusCode::OK, "{saved}");
    }

    /// A turn of planning of the project, as its job runs it. True: the job waits for its next turn.
    pub(super) async fn plan_turn(&self) -> bool {
        let job = job(PLAN, self.project);
        let cx = self.host.context(&VisibilityModule);
        match PlanSamples.run(&cx, &job).await {
            Ok(()) => false,
            Err(JobError::NotNow { wait, .. }) => {
                assert!(wait <= std::time::Duration::from_secs(300), "{wait:?}");
                true
            }
            Err(error) => panic!("a turn of planning failed: {error}"),
        }
    }

    /// Asks one slot, as its job does.
    pub(super) async fn sample(&self, slot: Uuid) -> Result<(), JobError> {
        let cx = self.host.context(&VisibilityModule);
        Sample.run(&cx, &job(SAMPLE, slot)).await
    }

    /// Collects the answer of the slow question of one slot, as its job does.
    pub(super) async fn collect(&self, slot: Uuid) -> Result<(), JobError> {
        let cx = self.host.context(&VisibilityModule);
        Collect.run(&cx, &job(COLLECT, slot)).await
    }

    /// The jobs of a kind that were queued, by the record they are about.
    pub(super) fn queued(&self, kind: &str) -> Vec<Uuid> {
        let jobs = self.host.jobs().into_iter();
        let of_kind = jobs.filter(|job| job.kind.as_str() == kind);
        of_kind.filter_map(|job| job.record).collect()
    }

    pub(super) async fn engine_id(&self, route: &str) -> Uuid {
        let txn = self
            .database
            .owner()
            .await
            .txn()
            .await
            .expect("a transaction");
        let found = engine::Entity::find()
            .filter(engine::Column::EngineKey.eq(route))
            .one(txn.conn())
            .await
            .expect("engines");
        found.expect("the engine").id
    }

    /// The slots of an engine, the earliest first.
    pub(super) async fn slots_of(&self, engine: Uuid) -> Vec<slot::Model> {
        let txn = self
            .database
            .owner()
            .await
            .txn()
            .await
            .expect("a transaction");
        slot::Entity::find()
            .filter(slot::Column::EngineId.eq(engine))
            .order_by_asc(slot::Column::DueAt)
            .all(txn.conn())
            .await
            .expect("slots")
    }

    pub(super) async fn slot(&self, id: Uuid) -> slot::Model {
        let txn = self
            .database
            .owner()
            .await
            .txn()
            .await
            .expect("a transaction");
        let found = slot::Entity::find_by_id(id).one(txn.conn()).await;
        found.expect("slots").expect("the slot")
    }

    pub(super) async fn answer_of_slot(&self, slot: Uuid) -> answer::Model {
        let txn = self
            .database
            .owner()
            .await
            .txn()
            .await
            .expect("a transaction");
        let found = answer::Entity::find()
            .filter(answer::Column::SlotId.eq(slot))
            .one(txn.conn())
            .await
            .expect("answers");
        found.expect("the answer of the slot")
    }
}

/// A job of the module about a record of the first workspace, as the queue hands it over.
pub(super) fn job(kind: JobKind, record: Uuid) -> Job {
    Job {
        id: JobId::new(&SystemIds),
        kind,
        workspace: Some(two_workspaces()[0].id),
        record: Some(record),
        attempt: 1,
        queued_at: TEST_NOW,
    }
}

fn dues(slots: &[slot::Model]) -> Vec<OffsetDateTime> {
    slots.iter().map(|one| one.due_at).collect()
}

/// A server with three new engines of the test, saved and planned once.
async fn three_new_engines(engine: Arc<Answering>) -> Server {
    let server = server_with_engine(engine).await;
    let engines = [
        choice("test-model", 3, true),
        choice("test-search", 1, true),
        choice("test-app", 1, true),
    ];
    server.choose(&engines).await;
    assert_eq!(
        server.queued("plan-samples"),
        [server.project],
        "saving starts the plan"
    );
    assert!(
        server.plan_turn().await,
        "the plan comes back for its next turn"
    );
    server
}

#[tokio::test]
async fn a_new_engine_is_planned_at_once_with_its_samples_a_cycle_apart() {
    let server = three_new_engines(Answering::new(false)).await;
    let model = server.slots_of(server.engine_id("test-model").await).await;
    let model_dues = dues(&model);
    assert_eq!(model_dues[0], TEST_NOW, "a new pair is asked at once");
    assert!(model_dues.len() >= 3, "{model_dues:?}");
    let gaps: Vec<Duration> = model_dues.windows(2).map(|two| two[1] - two[0]).collect();
    assert!(
        gaps.iter().all(|gap| *gap >= Duration::hours(6)),
        "{gaps:?}"
    );
    assert!(model_dues.iter().all(|due| *due < TEST_NOW + Duration::DAY));
    assert!(model.iter().all(|one| one.state == SlotState::Planned));
    let setup = server.slots_of(server.setup.engine).await;
    assert_eq!(
        setup.len(),
        1,
        "the engine left out is off and gets no slot"
    );
    let queued = server.queued("sample-answer");
    assert!(
        model.iter().all(|one| queued.contains(&one.id)),
        "each slot has its job"
    );
}

#[tokio::test]
async fn the_first_slots_answer_within_fifteen_minutes_and_keep_their_state() {
    let engine = Answering::new(false);
    let server = three_new_engines(engine.clone()).await;
    server.host.clock().advance(Duration::minutes(2));
    let mut firsts = Vec::new();
    for route in ["test-model", "test-search", "test-app"] {
        let first = server
            .slots_of(server.engine_id(route).await)
            .await
            .remove(0);
        server.sample(first.id).await.expect("the slot was asked");
        firsts.push(first.id);
    }
    let asked = engine.asked();
    assert_eq!(asked.len(), 3, "one question per engine");
    let market = (
        asked[0].market.country.as_str(),
        asked[0].market.language.as_str(),
    );
    assert_eq!(
        (asked[0].prompt.as_str(), market),
        ("Best salon booking app", ("US", "en"))
    );

    let (plain, searched, refused) = (
        server.answer_of_slot(firsts[0]).await,
        server.answer_of_slot(firsts[1]).await,
        server.answer_of_slot(firsts[2]).await,
    );
    assert!(
        plain.received_at - TEST_NOW <= Duration::minutes(15),
        "a new engine answers within 15 minutes"
    );
    assert_eq!(plain.source_ref, firsts[0].to_string());
    assert_eq!(
        (searched.model_version.as_deref(), searched.reported_cost),
        (Some("test-search-2026-02"), Some(18_000))
    );
    assert_eq!(refused.refused, Some(true));
    let mut states = Vec::new();
    for id in &firsts {
        let slot = server.slot(*id).await;
        states.push((slot.state, slot.price_estimate));
    }
    assert_eq!(
        states,
        [
            (SlotState::Answered, Some(10_000)),
            (SlotState::Answered, Some(20_000)),
            (SlotState::Refused, Some(30_000)),
        ],
        "each slot keeps its state and what it was expected to cost"
    );

    let kept = server.kept_with(searched.id).await;
    assert_eq!(
        kept.queries,
        ["best salon booking app", "salon booking app reviews"]
    );
    assert_eq!(
        kept.links,
        [
            [
                "https://www.reviews.example.com/salon-apps?utm_source=engine",
                "https://www.reviews.example.com/salon-apps",
                "reviews.example.com/salon-apps",
                "reviews.example.com",
            ],
            [
                "https://cedar.example.com/",
                "https://cedar.example.com/",
                "cedar.example.com/",
                "cedar.example.com",
            ],
        ],
        "a page cited three times in one answer counts once"
    );
    assert_eq!(kept.extras, 1);
    assert_eq!(
        kept.waiting, 2,
        "each new answer waits for its reading, and the refusal does not"
    );

    assert!(server.sample(firsts[0]).await.is_ok());
    assert_eq!(engine.asked().len(), 3, "a slot is never asked twice");
}

/// What came with an answer: its searches, its citations (as returned, clean, the key of the page, the site), how
/// many extras, and how many answers wait for their reading.
pub(super) struct KeptWith {
    queries: Vec<String>,
    pub(super) links: Vec<[String; 4]>,
    extras: u64,
    waiting: u64,
}

impl Server {
    pub(super) async fn kept_with(&self, answer: Uuid) -> KeptWith {
        let txn = self
            .database
            .owner()
            .await
            .txn()
            .await
            .expect("a transaction");
        let made = answer_search::Entity::find()
            .filter(answer_search::Column::AnswerId.eq(answer))
            .order_by_asc(answer_search::Column::Position)
            .all(txn.conn())
            .await
            .expect("searches");
        let links = citation::Entity::find()
            .filter(citation::Column::AnswerId.eq(answer))
            .order_by_asc(citation::Column::Position)
            .all(txn.conn())
            .await
            .expect("links");
        let extras = answer_extra::Entity::find()
            .filter(answer_extra::Column::AnswerId.eq(answer))
            .count(txn.conn())
            .await
            .expect("extras");
        let waiting = rebuild::Entity::find()
            .filter(rebuild::Column::Priority.eq(0))
            .count(txn.conn())
            .await
            .expect("rebuilds");
        KeptWith {
            queries: made.into_iter().map(|one| one.query).collect(),
            links: links
                .into_iter()
                .map(|one| [one.url_as_returned, one.url, one.page_key, one.domain])
                .collect(),
            extras,
            waiting,
        }
    }
}

#[tokio::test]
async fn the_route_status_says_of_each_engine_whether_it_shows_its_searches() {
    let server = three_new_engines(Answering::new(false)).await;
    let read = server.searches_of_routes().await;
    assert_eq!(
        read,
        [
            ("test-app".to_owned(), Value::Null, json!(0)),
            ("test-model".to_owned(), Value::Null, json!(0)),
            ("test-search".to_owned(), Value::Null, json!(0)),
        ],
        "nothing is known before an answer"
    );
    server.host.clock().advance(Duration::minutes(2));
    for route in ["test-model", "test-search", "test-app"] {
        let engine = server.engine_id(route).await;
        let first = server.slots_of(engine).await.remove(0);
        server.sample(first.id).await.expect("the slot was asked");
    }
    let read = server.searches_of_routes().await;
    assert_eq!(
        read,
        [
            ("test-app".to_owned(), json!("hidden"), json!(0)),
            ("test-model".to_owned(), json!("not_offered"), json!(0)),
            ("test-search".to_owned(), json!("shown"), json!(1)),
        ]
    );
}

impl Server {
    /// Each route of the test in the status: what it says of its searches, and how many answers showed them.
    async fn searches_of_routes(&self) -> Vec<(String, Value, Value)> {
        let (status, read) = self.send(&self.owner, Method::GET, "/status", None).await;
        assert_eq!(status, StatusCode::OK, "{read}");
        let routes = read["routes"].as_array().cloned().unwrap_or_default();
        let mut found: Vec<(String, Value, Value)> = routes
            .into_iter()
            .filter(|one| one["plugin"] == PLUGIN)
            .map(|one| {
                let route = one["route"].as_str().unwrap_or_default().to_owned();
                (route, one["searches"].clone(), one["searchesShown"].clone())
            })
            .collect();
        found.sort_by(|one, other| one.0.cmp(&other.0));
        found
    }
}

#[tokio::test]
async fn a_turn_adds_what_is_new_and_takes_back_what_is_off() {
    let server = server_with_engine(Answering::new(false)).await;
    server
        .choose(&[
            choice("test-model", 3, true),
            choice("test-search", 3, true),
        ])
        .await;
    server.plan_turn().await;
    let (model, search) = (
        server.engine_id("test-model").await,
        server.engine_id("test-search").await,
    );
    let (first_model, first_search) = (server.slots_of(model).await, server.slots_of(search).await);

    server.host.clock().advance(Duration::minutes(5));
    server.plan_turn().await;
    let within_the_day = |slots: &[slot::Model]| {
        let dues = dues(slots).into_iter();
        dues.filter(|due| *due < TEST_NOW + Duration::DAY)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        within_the_day(&server.slots_of(model).await),
        dues(&first_model),
        "within the day a turn adds nothing, and a pair once asked is not asked at once again"
    );

    server
        .choose(&[
            choice("test-model", 3, true),
            choice("test-search", 3, false),
        ])
        .await;
    server.plan_turn().await;
    let left = server.slots_of(search).await;
    assert_eq!(dues(&left), [TEST_NOW], "only the slot already due stays");
    let queued = server.queued("sample-answer");
    let taken_back = first_search.iter().skip(1);
    assert!(
        taken_back.map(|one| one.id).all(|id| !queued.contains(&id)),
        "the jobs of the slots taken back go with them"
    );
    assert_eq!(
        within_the_day(&server.slots_of(model).await),
        dues(&first_model)
    );

    server
        .choose(&[
            choice("test-model", 3, false),
            choice("test-search", 3, false),
        ])
        .await;
    assert!(
        !server.plan_turn().await,
        "a project with every engine off plans no next turn"
    );
    assert_eq!(
        server.slots_of(model).await.len(),
        1,
        "only the slot already due stays"
    );
}

#[tokio::test]
async fn a_slot_ends_skipped_or_failed_with_its_reason() {
    let engine = Answering::new(true);
    let server = server_with_engine(engine.clone()).await;
    server.plan_turn().await;
    let unreachable = server.slots_of(server.setup.engine).await;
    let waiting = unreachable
        .iter()
        .find(|one| one.state == SlotState::Planned);
    let waiting = waiting.expect("a slot of the stored engine");
    assert_ne!(
        waiting.due_at, TEST_NOW,
        "a pair asked before waits for its time"
    );
    server.sample(waiting.id).await.expect("skipped");
    let skipped = server.slot(waiting.id).await;
    assert_eq!(
        (skipped.state, skipped.reason),
        (SlotState::Skipped, Some(SkipReason::NoKey)),
        "a plugin the workspace cannot call"
    );

    server.choose(&[choice("test-model", 3, true)]).await;
    server.plan_turn().await;
    let model = server.slots_of(server.engine_id("test-model").await).await;
    let failed = server.sample(model[0].id).await;
    assert!(matches!(failed, Err(JobError::NotNow { .. })), "{failed:?}");
    let failed = server.slot(model[0].id).await;
    assert_eq!(
        (failed.state, failed.attempt, failed.answer_id),
        (SlotState::Planned, 1, None),
        "a failed attempt waits for the next one"
    );
    assert_eq!(engine.asked().len(), 1);

    server.choose(&[choice("test-model", 3, false)]).await;
    server.sample(model[1].id).await.expect("skipped");
    let off = server.slot(model[1].id).await;
    assert_eq!(
        (off.state, off.reason),
        (SlotState::Skipped, Some(SkipReason::EngineOff))
    );
    assert_eq!(
        engine.asked().len(),
        1,
        "no supplier is called for a skipped slot"
    );
}
