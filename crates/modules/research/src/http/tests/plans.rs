// SPDX-License-Identifier: Apache-2.0
//! Schedules, the watchlist and rank watches: what a caller gets, and what a turn of a schedule stores.

use std::collections::BTreeSet;

use axum::http::{Method, StatusCode};
use ever_pinler_core::moment;
use ever_pinler_core::principal::{Caller, Person, Principal, Role, WorkspaceKind};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_identity_api::testing::visitor;
use ever_pinler_jobs::{Job, JobEnd, JobError};
use ever_pinler_module_api::Module as _;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{TEST_NOW, operator_of, two_workspaces};
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _};
use serde_json::{Value, json};
use time::Duration;
use uuid::Uuid;

use super::{ELSEWHERE, PROJECT, RUNS, Server, VISITED, measure, request, server};
use crate::ResearchModule;
use crate::named_id::named_id;
use crate::tables::run;

const SCHEDULES: &str = "/v1/projects/01955000-0000-7000-8000-00000000c0fe/schedules";
const WATCHLIST: &str = "/v1/projects/01955000-0000-7000-8000-00000000c0fe/watchlist";

/// A request of a schedule: the run and its interval.
fn every(minutes: i64, run: Value) -> Value {
    let mut body = run;
    body["intervalMinutes"] = json!(minutes);
    body
}

fn members(value: &Value) -> BTreeSet<String> {
    let keys = value
        .as_object()
        .map(|object| object.keys().cloned().collect());
    keys.unwrap_or_default()
}

fn text_of(at: time::OffsetDateTime) -> String {
    moment::text(at).expect("a moment")
}

/// A visitor in their own workspace, as the guard sees one.
fn guest() -> Principal {
    let card = visitor(1);
    Principal {
        workspace: card.own_workspace.clone(),
        caller: Caller::Visitor {
            person: Person {
                id: card.id,
                own_workspace: card.own_workspace.id,
                role: Role::Owner,
            },
            expires_at: None,
        },
    }
}

fn listed(value: &Value) -> usize {
    value.as_array().map_or(0, Vec::len)
}

impl Server {
    /// The waiting turns of schedules.
    fn turns(&self) -> Vec<Job> {
        let jobs = self.host.jobs().into_iter();
        jobs.filter(|job| job.kind.as_str() == "schedule-due")
            .collect()
    }

    /// Takes the first turn that was queued for a schedule.
    async fn take_turn(&self) -> Result<(), JobError> {
        let cx = self.host.context(&ResearchModule);
        let declared = ResearchModule.jobs();
        let turn = self.turns().into_iter().next().expect("a turn");
        declared[1].handler.run(&cx, &turn).await
    }

    async fn runs(&self) -> Vec<Value> {
        let (status, runs) = self.send(Method::GET, RUNS, None).await;
        assert_eq!(status, StatusCode::OK, "{runs}");
        runs.as_array().cloned().unwrap_or_default()
    }

    /// The request keys of the runs of the first workspace, the oldest first.
    async fn request_keys(&self) -> Vec<Option<String>> {
        let scope = TenantScope::for_workspace(two_workspaces()[0].id);
        let cx = self.host.context(&ResearchModule);
        let txn = cx.txn(&scope).await.expect("a transaction");
        let rows = run::Entity::find()
            .filter(run::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
            .order_by_asc(run::Column::CreatedAt)
            .all(txn.conn())
            .await
            .expect("the runs");
        rows.into_iter().map(|row| row.request_key).collect()
    }

    async fn keep_schedule(&self, minutes: i64) -> Value {
        let body = every(minutes, measure(2, "espresso beans"));
        let (status, kept) = self.send(Method::POST, SCHEDULES, Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{kept}");
        kept
    }

    /// Makes a schedule through the guard of the server, which reads the request key.
    async fn schedule_keyed(&self, path: &str, body: Value, key: &str) -> (StatusCode, Value) {
        let sent = request(Method::POST, path, Some(&body), Some(key));
        self.through_guard(&self.owner, sent).await
    }

    async fn schedules(&self) -> usize {
        let (_, schedules) = self.send(Method::GET, SCHEDULES, None).await;
        listed(&schedules)
    }

    async fn toggle(&self, schedule: &Value, enabled: bool) -> Value {
        let id = schedule["id"].as_str().unwrap_or_default();
        let path = format!("{SCHEDULES}/{id}");
        let body = json!({ "enabled": enabled });
        let (status, toggled) = self.send(Method::PATCH, &path, Some(body)).await;
        assert_eq!(status, StatusCode::OK, "{toggled}");
        toggled
    }
}

#[tokio::test]
async fn a_schedule_is_kept_with_its_first_run_one_interval_away_and_its_turn_waiting() {
    let server = server().await;
    let kept = server.keep_schedule(60).await;
    let old = [
        "id",
        "projectId",
        "providerId",
        "capability",
        "input",
        "intervalMinutes",
        "nextRunAt",
        "enabled",
        "createdAt",
    ];
    assert_eq!(members(&kept), old.map(String::from).into());
    assert_eq!(kept["nextRunAt"], text_of(TEST_NOW + Duration::hours(1)));
    assert_eq!(kept["enabled"], true);
    assert_eq!(kept["intervalMinutes"], 60);
    assert_eq!(server.turns().len(), 1);
    assert_eq!(
        server.runs().await.len(),
        0,
        "the first run waits an interval"
    );
    let (status, schedules) = server.send(Method::GET, SCHEDULES, None).await;
    assert_eq!(status, StatusCode::OK, "{schedules}");
    assert_eq!(schedules[0]["id"], kept["id"]);
}

#[tokio::test]
async fn a_repeated_key_answers_the_schedule_and_another_request_with_the_key_is_refused() {
    let server = server().await;
    let sent = |minutes, term, key| {
        let body = every(minutes, measure(2, term));
        server.schedule_keyed(SCHEDULES, body, key)
    };
    let (status, first) = sent(60, "espresso", "weekly:espresso").await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let paused = server.toggle(&first, false).await;
    let (status, again) = sent(60, "espresso", "weekly:espresso").await;
    assert_eq!(status, StatusCode::CREATED, "{again}");
    assert_eq!(again, paused, "the schedule as it is now");
    let taken = (
        StatusCode::CONFLICT,
        json!("request_key_taken"),
        json!("This idempotency key belongs to another request."),
    );
    for (minutes, term) in [(120, "espresso"), (60, "filter coffee")] {
        let (status, answer) = sent(minutes, term, "weekly:espresso").await;
        let refused = (status, answer["code"].clone(), answer["message"].clone());
        assert_eq!(refused, taken, "{minutes} {term}");
    }
    assert_eq!((server.schedules().await, server.turns().len()), (1, 1));
    let (_, other) = sent(60, "espresso", "weekly:again").await;
    assert_ne!(other["id"], first["id"], "another key is another schedule");
    server.keep_schedule(60).await;
    server.keep_schedule(60).await;
    assert_eq!(
        server.schedules().await,
        4,
        "without a key each call makes one"
    );
}

#[tokio::test]
async fn a_key_sent_twice_at_once_makes_one_schedule_of_a_check() {
    let server = server().await;
    let check = Some(espresso_check("Espresso beans"));
    let (_, kept) = server.send(Method::POST, WATCHLIST, check).await;
    let item = kept["id"].as_str().unwrap_or_default();
    let path = format!("{WATCHLIST}/{item}/schedules");
    let sent = || {
        let body = json!({ "intervalMinutes": 1440 });
        server.schedule_keyed(&path, body, "daily")
    };
    let ((one, first), (two, second)) = tokio::join!(sent(), sent());
    assert_eq!((one, two), (StatusCode::CREATED, StatusCode::CREATED));
    assert_eq!(first, second);
    assert_eq!((server.schedules().await, server.turns().len()), (1, 1));
}

#[tokio::test]
async fn a_schedule_is_refused_with_the_sentences_of_the_old_app() {
    let server = server().await;
    let refused = |body: Value| server.send(Method::POST, SCHEDULES, Some(body));
    for minutes in [14, 525_601] {
        let (status, answer) = refused(every(minutes, measure(2, "espresso"))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{minutes}: {answer}");
    }
    let snapshot = json!({ "providerId": "made-up-serp", "capability": "read-page", "input": { "url": "https://harbor-cafe.example.com/", "html": "<p>Menu</p>" } });
    let (status, answer) = refused(every(60, snapshot)).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (
            StatusCode::BAD_REQUEST,
            Some(
                "Schedule a live measurement. An imported snapshot can only be measured on demand."
            )
        )
    );
    let unknown =
        json!({ "providerId": "made-up-serp", "capability": "no-such-offer", "input": {} });
    let (_, answer) = refused(every(60, unknown)).await;
    assert_eq!(
        answer["message"],
        "The selected provider does not support this capability."
    );
    let (_, answer) = refused(every(60, measure(9, "espresso"))).await;
    assert_eq!(
        answer["message"], "Enter one to five samples.",
        "the plan is checked as for a run"
    );
    server.supplier.switch(false);
    let (status, answer) = refused(every(60, measure(2, "espresso"))).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Some("This research provider is disabled.")
        )
    );
    server.supplier.switch(true);
    let guest = guest();
    let visited = format!("/v1/projects/{VISITED}/schedules");
    let body = every(60, measure(2, "espresso"));
    let (status, answer) = server
        .guarded(&guest, Method::POST, &visited, Some(body))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert_eq!(answer["code"], "ACCOUNT_REQUIRED");
    assert_eq!(answer["message"], "Sign up to schedule recurring research.");
    let [_, mut demo] = two_workspaces();
    demo.kind = WorkspaceKind::Demo;
    let elsewhere = format!("/v1/projects/{ELSEWHERE}/schedules");
    let body = every(60, measure(2, "espresso"));
    let caller = operator_of(&demo);
    let (status, answer) = server
        .guarded(&caller, Method::POST, &elsewhere, Some(body))
        .await;
    assert_eq!(
        (status, answer["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("DEMO_UNAVAILABLE"))
    );
    let path = format!("{SCHEDULES}/{}", Uuid::from_u128(5));
    let body = json!({ "enabled": false });
    let (status, answer) = server.send(Method::PATCH, &path, Some(body)).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (StatusCode::NOT_FOUND, Some("Schedule was not found."))
    );
    assert_eq!(server.turns().len(), 0, "nothing refused waits for a turn");
}

#[tokio::test]
async fn a_turn_stores_a_run_under_the_old_key_once_and_moves_on_past_what_it_missed() {
    let server = server().await;
    let kept = server.keep_schedule(60).await;
    let id = kept["id"].as_str().unwrap_or_default().to_owned();
    server.host.clock().advance(Duration::minutes(190));
    server.take_turn().await.expect("the turn is taken");
    let runs = server.runs().await;
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0]["scheduleId"], id.as_str());
    assert_eq!(runs[0]["status"], "queued");
    let first = format!("schedule:{id}:{}", text_of(TEST_NOW + Duration::hours(1)));
    assert_eq!(server.request_keys().await, vec![Some(first.clone())]);
    let by_hand = server.start(measure(2, "espresso beans")).await;
    assert_eq!(
        runs[0]["series"], by_hand["series"],
        "a turn measures the series of its run"
    );
    let (_, schedules) = server.send(Method::GET, SCHEDULES, None).await;
    assert_eq!(
        schedules[0]["nextRunAt"],
        text_of(TEST_NOW + Duration::hours(4))
    );
    assert_eq!(server.turns().len(), 2, "the next turn waits");
    server.take_turn().await.expect("a late copy of the turn");
    assert_eq!(
        server.runs().await.len(),
        2,
        "the copy stores no second run"
    );
    assert_eq!(server.turns().len(), 2, "and joins the waiting turn");
    server
        .collect(&runs[0])
        .await
        .expect("the run is collected");
    assert_eq!(server.read(&runs[0]).await["status"], "completed");
    server.host.clock().advance(Duration::minutes(50));
    server.take_turn().await.expect("the next turn");
    let keys: BTreeSet<Option<String>> = server.request_keys().await.into_iter().collect();
    let second = format!("schedule:{id}:{}", text_of(TEST_NOW + Duration::hours(4)));
    let by_hand_key = None;
    assert_eq!(
        keys,
        BTreeSet::from([Some(first), by_hand_key, Some(second)])
    );
}

#[tokio::test]
async fn a_turn_that_failed_for_good_still_queues_the_next_one() {
    let server = server().await;
    server.keep_schedule(60).await;
    server.host.clock().advance(Duration::minutes(70));
    let cx = server.host.context(&ResearchModule);
    let turn = server.turns().into_iter().next().expect("a turn");
    let failed = JobEnd::Failed {
        log: "the database was away".to_owned(),
    };
    let declared = ResearchModule.jobs();
    declared[1]
        .handler
        .ended(&cx, &turn, &failed)
        .await
        .expect("the end is kept");
    let (_, schedules) = server.send(Method::GET, SCHEDULES, None).await;
    assert_eq!(
        schedules[0]["nextRunAt"],
        text_of(TEST_NOW + Duration::hours(2))
    );
    assert_eq!(server.turns().len(), 2, "the next turn waits");
    assert_eq!(server.runs().await.len(), 0);
}

/// It is Monday, 09:00 in UTC.
#[tokio::test]
async fn a_schedule_at_a_chosen_hour_follows_the_clock_the_project_has_at_each_turn() {
    let server = server().await;
    let zone = |name| {
        server
            .projects
            .choose_time_zone(ProjectId(PROJECT), Some(name));
    };
    zone("Europe/Berlin");
    let mut body = every(1_440, measure(2, "espresso beans"));
    body["at"] = json!({ "time": "08:00" });
    let sent = |body: Value| server.schedule_keyed(SCHEDULES, body, "daily:espresso");
    let (status, kept) = sent(body.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{kept}");
    assert_eq!(kept["at"], json!({ "time": "08:00" }));
    assert_eq!(kept["nextRunAt"], "2026-03-03T07:00:00.000Z");
    let (_, again) = sent(body.clone()).await;
    assert_eq!(again, kept, "a repeated key");
    body["at"]["time"] = json!("09:00");
    let (status, other) = sent(body).await;
    assert_eq!(status, StatusCode::CONFLICT, "another hour: {other}");

    zone("Europe/Lisbon");
    server.host.clock().advance(Duration::hours(23));
    server.take_turn().await.expect("the turn is taken");
    assert_eq!(server.runs().await.len(), 1);
    let (_, schedules) = server.send(Method::GET, SCHEDULES, None).await;
    assert_eq!(schedules[0]["nextRunAt"], "2026-03-04T08:00:00.000Z");
}

#[tokio::test]
async fn a_chosen_time_needs_whole_days_and_a_chosen_day_whole_weeks() {
    let server = server().await;
    let refused = StatusCode::BAD_REQUEST;
    let at = |minutes, at: Value| {
        let mut body = every(minutes, measure(2, "espresso beans"));
        body["at"] = at;
        server.send(Method::POST, SCHEDULES, Some(body))
    };
    let (status, answer) = at(90, json!({ "time": "08:00" })).await;
    let days = "Choose an interval of whole days to run at a chosen time.";
    assert_eq!((status, &answer["message"]), (refused, &json!(days)));
    let sunday = json!({ "time": "08:00", "weekday": "sunday" });
    let (status, answer) = at(1_440, sunday.clone()).await;
    let weeks = "Choose an interval of whole weeks to run on a chosen day.";
    assert_eq!((status, &answer["message"]), (refused, &json!(weeks)));
    let (status, _) = at(1_440, json!({ "time": "24:00" })).await;
    assert_eq!(status, refused);
    assert_eq!(server.schedules().await, 0);

    // A project nobody chose a time zone for goes by UTC.
    let (status, kept) = at(10_080, sunday.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{kept}");
    assert_eq!(kept["at"], sunday);
    assert_eq!(kept["nextRunAt"], "2026-03-08T08:00:00.000Z");
}

#[tokio::test]
async fn a_paused_schedule_takes_no_turn_and_once_resumed_runs_once() {
    let server = server().await;
    let kept = server.keep_schedule(60).await;
    let paused = server.toggle(&kept, false).await;
    assert_eq!(paused["enabled"], false);
    assert_eq!(
        paused["nextRunAt"], kept["nextRunAt"],
        "a paused schedule keeps its time"
    );
    server.host.clock().advance(Duration::hours(2));
    server.take_turn().await.expect("the turn ends");
    assert_eq!(server.runs().await.len(), 0);
    let resumed = server.toggle(&kept, true).await;
    assert_eq!(resumed["enabled"], true);
    server.take_turn().await.expect("the turn is taken");
    assert_eq!(server.runs().await.len(), 1, "the missed turns run once");
    let (_, schedules) = server.send(Method::GET, SCHEDULES, None).await;
    assert_eq!(
        schedules[0]["nextRunAt"],
        text_of(TEST_NOW + Duration::hours(3))
    );
}

fn espresso_check(name: &str) -> Value {
    json!({ "name": name, "kind": "keyword", "providerId": "made-up-serp", "capability": "measure", "input": { "samples": 2, "term": "espresso beans" } })
}

#[tokio::test]
async fn a_check_is_kept_listed_run_like_a_run_by_hand_and_scheduled() {
    let server = server().await;
    let (status, kept) = server
        .send(
            Method::POST,
            WATCHLIST,
            Some(espresso_check("  Espresso beans  ")),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{kept}");
    assert_eq!(
        kept["name"], "Espresso beans",
        "the name is trimmed as before"
    );
    assert_eq!(kept["kind"], "keyword");
    let old = [
        "sourceRunId",
        "sourceObservation",
        "id",
        "projectId",
        "name",
        "kind",
        "providerId",
        "capability",
        "input",
        "createdAt",
    ];
    assert_eq!(members(&kept), old.map(String::from).into());
    assert_eq!(
        (
            kept["sourceRunId"].clone(),
            kept["sourceObservation"].clone()
        ),
        (Value::Null, Value::Null)
    );
    let mut unknown = espresso_check("Espresso");
    unknown["capability"] = json!("no-such-offer");
    let (status, answer) = server.send(Method::POST, WATCHLIST, Some(unknown)).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (StatusCode::BAD_REQUEST, Some("Unknown research operation."))
    );
    let mut brand = espresso_check("Espresso");
    brand["kind"] = json!("brand");
    let (status, _) = server.send(Method::POST, WATCHLIST, Some(brand)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, checks) = server.send(Method::GET, WATCHLIST, None).await;
    assert_eq!(listed(&checks), 1);
    let item = kept["id"].as_str().unwrap_or_default();
    let runs = format!("{WATCHLIST}/{item}/runs");
    let keyed = || request(Method::POST, &runs, None, Some("watch-1"));
    let (status, run) = server.through_guard(&server.owner, keyed()).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{run}");
    assert_eq!(
        (run["status"].as_str(), run["capability"].as_str()),
        (Some("queued"), Some("measure"))
    );
    assert_eq!(run["input"], kept["input"]);
    server.job_of(&run);
    let (_, again) = server.through_guard(&server.owner, keyed()).await;
    assert_eq!(
        again["id"], run["id"],
        "a repeated key answers the same run"
    );
    let missing = format!("{WATCHLIST}/{}/runs", Uuid::from_u128(5));
    let (status, answer) = server.send(Method::POST, &missing, None).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (StatusCode::NOT_FOUND, Some("Watchlist item was not found."))
    );
    let scheduled = format!("{WATCHLIST}/{item}/schedules");
    let body = json!({ "intervalMinutes": 1440 });
    let (status, schedule) = server.send(Method::POST, &scheduled, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED, "{schedule}");
    assert_eq!(
        (schedule["capability"].clone(), schedule["input"].clone()),
        (kept["capability"].clone(), kept["input"].clone())
    );
    assert_eq!(schedule["nextRunAt"], text_of(TEST_NOW + Duration::days(1)));
    let guest = guest();
    let visited = format!("/v1/projects/{VISITED}/watchlist/{item}/schedules");
    let body = json!({ "intervalMinutes": 1440 });
    let (status, answer) = server
        .guarded(&guest, Method::POST, &visited, Some(body))
        .await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (
            StatusCode::FORBIDDEN,
            Some("Sign up to schedule recurring research.")
        )
    );
}

/// The path of the rank watch of a finding of a run.
fn rank_watch(run: &Value, index: i64) -> String {
    let id = run["id"].as_str().unwrap_or_default();
    format!("{RUNS}/{id}/observations/{index}/rank-watch")
}

#[tokio::test]
async fn a_keyword_a_run_found_is_drafted_with_the_suppliers_that_can_follow_it() {
    let server = server().await;
    let found = json!({ "providerId": "made-up-serp", "capability": "find-keywords", "input": { "term": "espresso", "locationCode": 2826 } });
    let run = server.start(found).await;
    let (status, answer) = server.send(Method::GET, &rank_watch(&run, 0), None).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("The source run must be complete.")
        )
    );
    server.collect(&run).await.expect("the run is collected");
    let (status, draft) = server.send(Method::GET, &rank_watch(&run, 0), None).await;
    assert_eq!(status, StatusCode::OK, "{draft}");
    assert_eq!(
        draft,
        json!({
            "keyword": "espresso beans",
            "market": "GB",
            "language": "en",
            "locationCode": 2826,
            "providers": [{ "id": "made-up-serp", "name": "Made-up search results", "devices": ["desktop", "mobile"], "countryInput": true }]
        })
    );
    let refusals = [
        (
            1,
            StatusCode::BAD_REQUEST,
            "This observation has no trackable keyword.",
        ),
        (
            2,
            StatusCode::BAD_REQUEST,
            "This observation has no trackable keyword.",
        ),
        (
            3,
            StatusCode::CONFLICT,
            "The recorded language differs from the project language.",
        ),
        (
            9,
            StatusCode::NOT_FOUND,
            "Source observation was not found.",
        ),
    ];
    for (index, expected, sentence) in refusals {
        let (status, answer) = server
            .send(Method::GET, &rank_watch(&run, index), None)
            .await;
        assert_eq!(
            (status, answer["message"].as_str()),
            (expected, Some(sentence)),
            "{index}"
        );
    }
    let unknown = json!({ "id": Uuid::from_u128(5) });
    let (status, answer) = server
        .send(Method::GET, &rank_watch(&unknown, 0), None)
        .await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (StatusCode::NOT_FOUND, Some("Source run was not found."))
    );
}

#[tokio::test]
async fn a_keyword_a_run_found_is_followed_with_a_rank_supplier_once() {
    let server = server().await;
    let found = json!({ "providerId": "made-up-serp", "capability": "find-keywords", "input": { "term": "espresso", "locationCode": 2826 } });
    let run = server.start(found).await;
    server.collect(&run).await.expect("the run is collected");
    let first = rank_watch(&run, 0);
    let save = |body: Value| server.send(Method::POST, &first, Some(body));
    let (status, answer) = save(json!({ "providerId": "made-up-serp" })).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (StatusCode::BAD_REQUEST, Some("Select an available device."))
    );
    let (_, answer) = save(json!({ "providerId": "made-up-serp", "device": "tablet" })).await;
    assert_eq!(answer["message"], "Select an available device.");
    let (status, answer) = save(json!({ "providerId": "other-serp", "device": "mobile" })).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (
            StatusCode::CONFLICT,
            Some("Select a configured rank provider that supports this location.")
        )
    );
    let (status, kept) = save(json!({ "providerId": "made-up-serp", "device": "mobile" })).await;
    assert_eq!(status, StatusCode::CREATED, "{kept}");
    let run_id = run["id"].as_str().unwrap_or_default();
    let source = format!("pinler/discovery/[\"{run_id}\",0,\"made-up-serp\",\"mobile\"]");
    assert_eq!(kept["id"], named_id(PROJECT, &source).to_string());
    assert_eq!(
        (
            kept["name"].clone(),
            kept["kind"].clone(),
            kept["capability"].clone()
        ),
        (json!("espresso beans"), json!("keyword"), json!("rank"))
    );
    assert_eq!(
        kept["input"],
        json!({ "keyword": "espresso beans", "device": "mobile", "country": "GB", "locationCode": 2826 })
    );
    assert_eq!(
        (
            kept["sourceRunId"].as_str(),
            kept["sourceObservation"].as_i64()
        ),
        (Some(run_id), Some(0))
    );
    let (_, again) = save(json!({ "providerId": "made-up-serp", "device": "mobile" })).await;
    assert_eq!(
        again["id"], kept["id"],
        "saving the same choice keeps one check"
    );
    let (_, checks) = server.send(Method::GET, WATCHLIST, None).await;
    assert_eq!(listed(&checks), 1);
    server.supplier.switch(false);
    let (_, draft) = server.send(Method::GET, &rank_watch(&run, 0), None).await;
    assert_eq!(
        draft["providers"],
        json!([]),
        "a supplier switched off follows nothing"
    );
}
