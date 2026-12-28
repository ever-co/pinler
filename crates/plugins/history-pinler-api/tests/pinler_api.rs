// SPDX-License-Identifier: Apache-2.0
//! The plugin reads the answers of the live app's runs oldest first over its newest-first list, loses and repeats none
//! when runs come in between two pages, waits for a run still asked, and says what a refused key and a busy service
//! mean.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ever_pinler_answer_engine_api::{EngineKind, Link, Market, SearchesOffer};
use ever_pinler_answer_history_api::testing::conformance::{self, Bench};
use ever_pinler_answer_history_api::{AnswerHistory, HistoryPage, StoredAnswer, StoredAnswers};
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Answer, Call, Failure};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Outbound, OutboundError,
};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, registration_problems};
use ever_pinler_plugin_history_pinler_api::{KEY_REFUSED, PLUGIN_ID, PinlerApi};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use serde_json::{Value, json};
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

const KEY: &str = "made-up-key";
const PROJECT: &str = "6f1c2b0a-1d2e-4f3a-9b8c-7d6e5f4a3b2c";
const UNKNOWN_PROJECT: &str = "0d9e8f7a-6b5c-4d3e-8f2a-1b0c9d8e7f6a";
const RECORDED: &str = include_str!("../fixtures/runs.json");
const DAYS: i64 = 90;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn stamp(moment: OffsetDateTime) -> String {
    moment.format(&Rfc3339).expect("a time")
}

/// The live app as far as `listRuns` goes: the runs of one project, newest first by creation time and id.
#[derive(Default)]
struct LiveApp {
    runs: Mutex<Vec<Value>>,
    questions: Mutex<usize>,
    /// A run that comes in once this many questions were asked.
    late: Mutex<Option<(usize, Value)>>,
}

impl LiveApp {
    fn with(runs: Vec<Value>) -> Arc<Self> {
        let app = Self::default();
        for run in runs {
            app.add(run);
        }
        Arc::new(app)
    }

    fn add(&self, run: Value) {
        let mut runs = lock(&self.runs);
        runs.push(run);
        let key = |run: &Value| (run["createdAt"].to_string(), run["id"].to_string());
        runs.sort_by_key(|run| std::cmp::Reverse(key(run)));
    }

    fn set_status(&self, id: &str, status: &str) {
        let mut runs = lock(&self.runs);
        if let Some(run) = runs.iter_mut().find(|run| run["id"] == id) {
            run["status"] = json!(status);
        }
    }

    fn answer(&self, request: &HttpRequest) -> (u16, Vec<(String, String)>, Value) {
        let asked = {
            let mut questions = lock(&self.questions);
            *questions += 1;
            *questions
        };
        let due = lock(&self.late)
            .as_ref()
            .is_some_and(|(after, _)| asked > *after);
        if due && let Some((_, run)) = lock(&self.late).take() {
            self.add(run);
        }
        let key = request
            .headers
            .iter()
            .find(|(name, _)| name == "authorization")
            .map(|(_, value)| value.as_str());
        match key {
            Some("Bearer busy-key") => {
                let wait = vec![("retry-after".to_owned(), "120".to_owned())];
                return (429, wait, json!({ "message": "Too many requests." }));
            }
            Some(key) if key == format!("Bearer {KEY}") => {}
            _ => {
                return (
                    401,
                    Vec::new(),
                    json!({ "message": "Invalid integration key." }),
                );
            }
        }
        let project = request
            .url
            .path()
            .strip_prefix("/v1/projects/")
            .and_then(|rest| rest.strip_suffix("/runs"));
        if project != Some(PROJECT) {
            return (404, Vec::new(), json!({ "message": "Project not found." }));
        }
        let query: BTreeMap<String, String> = request.url.query_pairs().into_owned().collect();
        let number = |name: &str| query[name].parse::<usize>().expect("a number");
        let runs = lock(&self.runs).clone();
        let page: Vec<Value> = runs
            .into_iter()
            .skip(number("offset"))
            .take(number("limit"))
            .collect();
        (200, Vec::new(), Value::Array(page))
    }
}

struct OnePiece(Option<Vec<u8>>);

#[async_trait]
impl BodyReader for OnePiece {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(self.0.take())
    }
}

#[async_trait]
impl Outbound for LiveApp {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let (status, headers, body) = self.answer(&request);
        Ok(HttpStream {
            status,
            url: request.url.clone(),
            headers,
            body: Box::new(OnePiece(Some(body.to_string().into_bytes()))),
        })
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

/// The source the plugin registers for an account with this key, built as the host builds it.
fn history(app: &Arc<LiveApp>, key: &str) -> Arc<dyn AnswerHistory> {
    let host = HostHandle::builder(PLUGIN_ID, Arc::new(FixedClock::at(TEST_NOW)))
        .credentials([("apiKey", key)])
        .outbound(app.clone())
        .build();
    let mut registrar = Registrar::default();
    PinlerApi.register(&mut registrar);
    let registration = registrar.into_registrations().remove(0);
    let built = (registration.factory)(host).expect("a source");
    built.get::<dyn AnswerHistory>().expect("the contract")
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn run_id(day: i64, part: u64) -> String {
    format!("{:08x}-0000-4000-8000-{part:012x}", day.unsigned_abs())
}

fn first_day() -> OffsetDateTime {
    TEST_NOW - Duration::days(DAYS)
}

fn a_run(id: &str, created: OffsetDateTime, status: &str, observations: &[Value]) -> Value {
    json!({
        "id": id, "projectId": PROJECT, "scheduleId": null, "providerId": "answers",
        "capability": "answers", "input": {}, "series": "0".repeat(64), "status": status,
        "error": null, "observations": observations, "recommendations": [], "cost": null,
        "createdAt": stamp(created), "startedAt": stamp(created),
        "completedAt": stamp(created + Duration::seconds(40)),
    })
}

fn an_answer(
    prompt: &str,
    engine: &str,
    method: &str,
    market: [&str; 2],
    at: OffsetDateTime,
) -> Value {
    let details = json!({
        "engine": engine, "method": method, "observedAt": stamp(at + Duration::seconds(30)),
        "prompt": prompt, "market": market[0], "language": market[1],
    });
    json!({ "kind": "answer", "label": prompt, "value": "Acme Booking takes deposits.", "details": details })
}

/// A day of the schedule: an app in the US with a cited page, a model in Germany, and a mention the module reads
/// again; then an audit run with no answer.
fn day(number: i64) -> [Value; 2] {
    let at = first_day() + Duration::days(number);
    let cited = json!({
        "kind": "citation", "label": "Acme Booking", "value": "https://acme.test/",
        "url": "https://acme.test/?utm_source=chat", "details": {},
    });
    let mention = json!({ "kind": "mention", "label": "Acme Booking", "value": 1, "details": {} });
    let observations = vec![
        an_answer(
            "best salon booking app",
            "chat-app",
            "search-surface",
            ["US", "en"],
            at,
        ),
        cited,
        mention,
        an_answer(
            "Software für Terminbuchung im Salon",
            "model-api",
            "model-api",
            ["DE", "de"],
            at,
        ),
    ];
    let score = json!({ "kind": "score", "label": "Performance", "value": 91, "details": {} });
    let mut audit = a_run(
        &run_id(number, 2),
        at + Duration::hours(1),
        "completed",
        &[score],
    );
    audit["capability"] = json!("audit");
    [
        a_run(&run_id(number, 1), at, "completed", &observations),
        audit,
    ]
}

fn ninety_days() -> Vec<Value> {
    (0..DAYS).flat_map(day).collect()
}

async fn every_page(history: &dyn AnswerHistory, limit: u32) -> Vec<StoredAnswer> {
    let mut all = Vec::new();
    let mut cursor = None;
    loop {
        let page = HistoryPage {
            project: PROJECT.to_owned(),
            cursor,
            limit,
        };
        let listed = history.list(&call(), page).await.expect("a page");
        all.extend(listed.answers);
        let Some(next) = listed.next else {
            return all;
        };
        cursor = Some(next);
    }
}

async fn first_page(history: &dyn AnswerHistory, cursor: Option<String>) -> Answer<StoredAnswers> {
    let page = HistoryPage {
        project: PROJECT.to_owned(),
        cursor,
        limit: 200,
    };
    history.list(&call(), page).await
}

struct Days(Arc<dyn AnswerHistory>);

impl Bench for Days {
    fn history(&self) -> Arc<dyn AnswerHistory> {
        Arc::clone(&self.0)
    }

    fn project(&self) -> String {
        PROJECT.to_owned()
    }

    fn empty_project(&self) -> String {
        UNKNOWN_PROJECT.to_owned()
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_source() {
    let app = LiveApp::with(ninety_days().into_iter().take(20).collect());
    conformance::history(&Days(history(&app, KEY))).await;
}

#[tokio::test]
async fn ninety_days_of_runs_come_oldest_first_with_their_engine_market_and_links() {
    let app = LiveApp::with(ninety_days());
    let all = every_page(&*history(&app, KEY), 7).await;
    assert_eq!(all.len(), 180);
    let ids: BTreeSet<&str> = all.iter().map(|one| one.source_id.as_str()).collect();
    assert_eq!(ids.len(), 180, "no answer twice");
    let days: BTreeSet<time::Date> = all.iter().map(|one| one.asked_at.date()).collect();
    assert_eq!(days.len(), 90);
    let first = &all[0];
    assert_eq!(first.source_id, format!("{}:0000", run_id(0, 1)));
    assert_eq!(
        (first.engine.as_str(), first.kind, first.prompt.as_str()),
        ("chat-app", EngineKind::App, "best salon booking app")
    );
    assert_eq!(first.market, Market::new("US", "en"));
    assert_eq!(
        (first.asked_at, first.received_at),
        (first_day(), first_day() + Duration::seconds(30))
    );
    let link = Link {
        url: "https://acme.test/?utm_source=chat".to_owned(),
        title: Some("Acme Booking".to_owned()),
    };
    assert_eq!(first.answer.links, [link]);
    assert_eq!(first.answer.searches.state, SearchesOffer::Hidden);
    let model = &all[1];
    assert_eq!(model.source_id, format!("{}:0001", run_id(0, 1)));
    assert_eq!(
        (model.kind, model.answer.searches.state),
        (EngineKind::Model, SearchesOffer::NotOffered)
    );
    assert_eq!(model.market, Market::new("DE", "de"));
    assert!(
        model.answer.links.is_empty(),
        "the citations of an answer stop at the next answer"
    );
    let whole = every_page(&*history(&app, KEY), 200).await;
    assert_eq!(whole, all, "the size of a page changes nothing");
}

#[tokio::test]
async fn runs_that_come_in_between_two_pages_are_neither_lost_nor_repeated() {
    let app = LiveApp::with(ninety_days());
    let late = day(DAYS)[0].clone();
    *lock(&app.late) = Some((40, late));
    let all = every_page(&*history(&app, KEY), 7).await;
    let ids: BTreeSet<&str> = all.iter().map(|one| one.source_id.as_str()).collect();
    assert_eq!((all.len(), ids.len()), (182, 182));
    let last = &all[181];
    assert_eq!(last.source_id, format!("{}:0001", run_id(DAYS, 1)));
}

#[tokio::test]
async fn a_run_still_asked_ends_the_list_until_it_is_done_and_a_stuck_one_is_passed_over() {
    let mut runs = ninety_days();
    let answers = |at| {
        vec![an_answer(
            "best salon booking app",
            "chat-app",
            "search-surface",
            ["US", "en"],
            at,
        )]
    };
    let stuck_at = TEST_NOW - Duration::days(3) + Duration::minutes(30);
    runs.push(a_run(
        &run_id(500, 1),
        stuck_at,
        "running",
        &answers(stuck_at),
    ));
    let asked_at = TEST_NOW - Duration::hours(2);
    runs.push(a_run(
        &run_id(501, 1),
        asked_at,
        "running",
        &answers(asked_at),
    ));
    let done_at = TEST_NOW - Duration::hours(1);
    runs.push(a_run(
        &run_id(502, 1),
        done_at,
        "completed",
        &answers(done_at),
    ));
    let app = LiveApp::with(runs);
    let history = history(&app, KEY);
    let all = every_page(&*history, 200).await;
    assert_eq!(
        all.len(),
        180,
        "the list ends for now at the run still asked"
    );

    app.set_status(&run_id(501, 1), "completed");
    let all = every_page(&*history, 200).await;
    let last: Vec<&str> = all[180..]
        .iter()
        .map(|one| one.source_id.as_str())
        .collect();
    let expected = [
        format!("{}:0000", run_id(501, 1)),
        format!("{}:0000", run_id(502, 1)),
    ];
    assert_eq!(
        last, expected,
        "a run stuck for days gives nothing and holds nothing up"
    );
}

#[tokio::test]
async fn the_recorded_runs_read_as_the_live_app_wrote_them() {
    let recorded: Value = serde_json::from_str(RECORDED).expect("the recorded runs");
    let runs = recorded["runs"].as_array().cloned().unwrap_or_default();
    let app = LiveApp::with(runs);
    let all = every_page(&*history(&app, KEY), 200).await;
    let shown: Vec<(&str, &str, &str, EngineKind, &str, usize)> = all
        .iter()
        .map(|one| {
            (
                one.source_id.as_str(),
                one.engine.as_str(),
                one.prompt.as_str(),
                one.kind,
                one.market.country.as_str(),
                one.answer.links.len(),
            )
        })
        .collect();
    let schedule = "7a1b2c3d-4e5f-4a6b-8c7d-0e1f2a3b4c5d";
    let first = format!("{schedule}:0000");
    let second = format!("{schedule}:0001");
    let not_reported = "9c8b7a6d-5e4f-4d3c-9b2a-1f0e9d8c7b6a:0000";
    assert_eq!(
        shown,
        [
            (
                first.as_str(),
                "chat-app",
                "best salon booking app",
                EngineKind::App,
                "US",
                2
            ),
            (
                second.as_str(),
                "made-up-model",
                "best salon booking app",
                EngineKind::Model,
                "US",
                0
            ),
            (
                not_reported,
                "search-app",
                "salon software with deposits",
                EngineKind::App,
                "GB",
                1
            ),
        ],
        "a failed run and an audit give no answer; a market not reported is the project's"
    );
    assert_eq!(
        all[1].answer.model_version.as_deref(),
        Some("made-up-model-2026-08-07")
    );
}

#[tokio::test]
async fn a_refused_key_waits_for_a_person_and_a_busy_service_says_when_to_try_again() {
    let app = LiveApp::with(ninety_days());
    let refused = first_page(&*history(&app, "revoked-key"), None).await;
    let refused = refused.expect_err("a refused key");
    assert_eq!(refused.kind, Failure::Halt);
    assert_eq!(refused.person.as_deref(), Some(KEY_REFUSED));
    let busy = first_page(&*history(&app, "busy-key"), None).await;
    let busy = busy.expect_err("a busy service");
    assert_eq!((busy.kind, busy.wait_seconds), (Failure::Retry, Some(120)));
    let made_up = first_page(&*history(&app, KEY), Some("1~salon~0".to_owned())).await;
    assert_eq!(
        made_up.expect_err("a made-up cursor").kind,
        Failure::Permanent
    );
}

#[test]
fn the_manifest_is_sound_and_matches_what_is_registered() {
    assert_eq!(registration_problems(&PinlerApi), Vec::<String>::new());
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    let manifest = PinlerApi.manifest();
    assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    assert!(!manifest.fake);
    let only_the_key = ["apiKey"].into_iter().collect();
    assert!(manifest.credentials.is_complete(&only_the_key));
    let only_the_address = ["baseUrl"].into_iter().collect();
    assert!(!manifest.credentials.is_complete(&only_the_address));
}
