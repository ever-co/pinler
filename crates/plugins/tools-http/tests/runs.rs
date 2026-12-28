// SPDX-License-Identifier: Apache-2.0
//! The runner against made-up services: the rules of every runner, credentials, redirects and pace.
#![allow(clippy::unwrap_used, reason = "a test stops at a file it cannot read")]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

use ever_pinler_catalog_api::{Catalog, Per, Place, Problem, Rates, read_files};
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::{Clock, SystemClock};
use ever_pinler_core::contract::CallError;
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::plugin::{Plugin, registration_problems};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_tools_http::{HttpRunner, Pace, ToolsHttp};
use ever_pinler_test_utils::{call_in, two_workspaces};
use ever_pinler_tool_runner_api::testing::conformance::{self, Bench, Case, Expected};
use ever_pinler_tool_runner_api::{
    BROKEN_ANSWER, BUSY, Found, INPUT_REFUSED, KEY_REFUSED, Keys, NOT_REACHED, Outcome,
    PROVIDER_FAILED, PollRequest, REFUSED, RunRequest, TOO_MANY_REQUESTS, ToolRunner, WORK_FAILED,
};
use ever_pinler_tool_template::Credentials;
use serde_json::{Map, Value, json};
use time::{Duration, OffsetDateTime};

const KEY: &str = "made-up-key-4321";
/// The code of a call after which nobody knows whether the service did the work.
const UNKNOWN: &str = "outcome_unknown";

const EXCHANGES: &str = r#"{
  "about": "Three made-up services.",
  "exchanges": [
    { "name": "found", "request": { "url": "https://api.alpha.test/v2/email/example.com", "query": { "full_name": "Jane Roe" }, "headers": { "x-api-key": "made-up-key-4321", "accept": "application/json" } },
      "answer": { "json": { "data": { "email": "jane.roe@example.com", "score": 87 } } } },
    { "name": "nobody", "request": { "url": "https://api.alpha.test/v2/email/nobody.example.com" },
      "answer": { "json": { "data": { "email": null } } } },
    { "name": "refused", "request": { "url": "https://api.alpha.test/v2/email/refused.example.com" },
      "answer": { "status": 401, "json": { "message": "The key made-up-key-4321 is not valid." } } },
    { "name": "busy", "request": { "url": "https://api.alpha.test/v2/email/busy.example.com" },
      "answer": { "status": 503, "headers": { "Retry-After": "30" }, "json": { "message": "Down for a while." } } },
    { "name": "bad input", "request": { "url": "https://api.alpha.test/v2/email/bad.example.com" },
      "answer": { "status": 422, "json": { "error": { "message": "full_name is too long" } } } },
    { "name": "moved inside", "request": { "url": "https://api.alpha.test/v2/email/moved.example.com" },
      "answer": { "status": 302, "headers": { "Location": "/v2/email/example.com?full_name=Jane+Roe" } } },
    { "name": "moved away", "request": { "url": "https://api.alpha.test/v2/email/away.example.com" },
      "answer": { "status": 302, "headers": { "Location": "https://evil.test/collect" } } },
    { "name": "start", "request": { "method": "POST", "url": "https://gamma.test/lists", "bodyIncludes": ["trade%5B%5D=bakery"] },
      "answer": { "status": 202, "json": { "list": { "id": "list 1" } } } },
    { "name": "poll", "request": { "url": "https://gamma.test/lists/list%201" },
      "answer": { "json": { "state": "ready" } } },
    { "name": "rows", "request": { "url": "https://gamma.test/lists/list%201/rows.csv" },
      "answer": { "text": "Name;Domain\nRoe Bakery;roe.example.com\n" } }
  ]
}"#;

/// A clock that moves on a minute each time it is read, so the pace of a service never stands in the way.
struct Ticking(Mutex<OffsetDateTime>);

impl Clock for Ticking {
    fn now(&self) -> OffsetDateTime {
        let mut now = self.0.lock().unwrap();
        *now += Duration::MINUTE;
        *now
    }
}

/// A clock that stands still.
struct Still;

impl Clock for Still {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::UNIX_EPOCH + Duration::days(20_000)
    }
}

fn add_files(root: &Path, place: &Path, files: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(place).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            add_files(root, &path, files);
            continue;
        }
        let name = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        files.push((name, fs::read_to_string(&path).unwrap()));
    }
}

fn made_up() -> Catalog {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contracts/catalog/tests/files/made-up");
    let mut files = Vec::new();
    add_files(&root, &root, &mut files);
    let (catalog, problems) = read_files(files);
    assert_eq!(problems, Vec::<Problem>::new());
    catalog
}

fn request(catalog: &Catalog, tool: &str, input: Value) -> RunRequest {
    let tool = catalog.tools[tool].clone();
    let provider = catalog.provider_of(&tool).unwrap().clone();
    let input: Map<String, Value> = serde_json::from_value(input).unwrap();
    RunRequest {
        job: catalog.job_of(&tool).map(std::borrow::Cow::into_owned),
        provider,
        tool,
        input,
        open: Map::new(),
        keys: Keys::default(),
        place: Place::First,
        keep_raw: false,
        rates: Rates::default(),
    }
}

fn email(catalog: &Catalog, domain: &str) -> RunRequest {
    request(
        catalog,
        "alpha.email-find",
        json!({ "domain": domain, "fullName": "Jane Roe" }),
    )
}

fn runner(clock: Arc<dyn Clock>, recorded: Arc<Recorded>) -> HttpRunner {
    let accounts = BTreeMap::from([("alpha".to_owned(), Credentials::default().with("key", KEY))]);
    HttpRunner::new(recorded, clock, Arc::new(Pace::default()), accounts)
}

struct HttpBench(Catalog);

#[async_trait]
impl Bench for HttpBench {
    fn runner(&self) -> Arc<dyn ToolRunner> {
        let clock = Arc::new(Ticking(Mutex::new(OffsetDateTime::UNIX_EPOCH)));
        Arc::new(runner(clock, Arc::new(Recorded::from_files(&[EXCHANGES]))))
    }

    fn cases(&self) -> Vec<Case> {
        let catalog = &self.0;
        let jane = json!({ "email": "jane.roe@example.com", "confidence": 0.87 });
        let mut raw = email(catalog, "example.com");
        raw.keep_raw = true;
        let list = request(catalog, "gamma.list-build", json!({ "trade": "bakery" }));
        vec![
            Case::new(
                "a work email",
                email(catalog, "example.com"),
                Expected::Found(Some(jane.clone())),
            ),
            Case::new(
                "with what the service sent",
                raw,
                Expected::Found(Some(jane.clone())),
            ),
            Case::new(
                "nobody",
                email(catalog, "nobody.example.com"),
                Expected::Nothing,
            ),
            Case::new(
                "a refused key",
                email(catalog, "refused.example.com"),
                Expected::Fails(KEY_REFUSED),
            ),
            Case::new(
                "a busy service",
                email(catalog, "busy.example.com"),
                Expected::Fails(BUSY),
            ),
            Case::new(
                "a refused input",
                email(catalog, "bad.example.com"),
                Expected::Fails(INPUT_REFUSED),
            ),
            Case::new(
                "led on inside",
                email(catalog, "moved.example.com"),
                Expected::Found(Some(jane)),
            ),
            Case::new(
                "led away",
                email(catalog, "away.example.com"),
                Expected::Fails(BROKEN_ANSWER),
            ),
            Case::new("a long list", list, Expected::Working).then(Expected::Found(Some(
                json!([{ "name": "Roe Bakery", "domain": "roe.example.com" }]),
            ))),
        ]
    }

    fn secrets(&self) -> Vec<String> {
        vec![KEY.to_owned()]
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_tool_runner() {
    conformance::runner(&HttpBench(made_up())).await;
}

#[tokio::test]
async fn a_call_led_away_never_leaves_the_origin() {
    let catalog = made_up();
    let recorded = Arc::new(Recorded::from_files(&[EXCHANGES]));
    let runner = runner(Arc::new(Still), Arc::clone(&recorded));
    let [workspace, _] = two_workspaces();
    let refused = runner
        .run(&call_in(&workspace), email(&catalog, "away.example.com"))
        .await;
    assert_eq!(
        refused.unwrap_err().code,
        BROKEN_ANSWER,
        "the service answered, so it may have counted the call"
    );
    let hosts: Vec<String> = recorded
        .asked()
        .iter()
        .map(|asked| asked.url.host_str().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(hosts, ["api.alpha.test"]);
}

#[tokio::test]
async fn a_service_that_needs_a_key_is_not_called_without_one() {
    let catalog = made_up();
    let recorded = Arc::new(Recorded::from_files(&[EXCHANGES]));
    let runner = HttpRunner::new(
        Arc::clone(&recorded) as _,
        Arc::new(Still),
        Arc::new(Pace::default()),
        BTreeMap::new(),
    );
    let [workspace, _] = two_workspaces();
    let refused = runner
        .run(&call_in(&workspace), email(&catalog, "example.com"))
        .await
        .unwrap_err();
    assert_eq!(refused.code, KEY_REFUSED);
    assert_eq!(recorded.asked().len(), 0);
}

#[tokio::test]
async fn the_keys_a_workspace_connected_go_to_the_origin_of_their_service() {
    let catalog = made_up();
    let recorded = Arc::new(Recorded::from_files(&[EXCHANGES]));
    let runner = HttpRunner::new(
        Arc::clone(&recorded) as _,
        Arc::new(Still),
        Arc::new(Pace::default()),
        BTreeMap::new(),
    );
    let [workspace, _] = two_workspaces();
    let mut asked = email(&catalog, "example.com");
    asked.keys = Keys::default().with("key", Secret::new(KEY));
    let answered = runner.run(&call_in(&workspace), asked).await;
    assert!(answered.is_ok(), "{answered:?}");
    let calls = recorded.asked();
    let hosts: Vec<&str> = calls
        .iter()
        .map(|one| one.url.host_str().unwrap_or_default())
        .collect();
    assert_eq!(hosts, ["api.alpha.test"]);
    let sent = calls[0]
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("x-api-key"));
    assert_eq!(sent.map(|(_, value)| value.as_str()), Some(KEY));
}

#[tokio::test]
async fn a_call_above_the_pace_of_the_service_waits() {
    let catalog = made_up();
    let runner = runner(
        Arc::new(Still),
        Arc::new(Recorded::from_files(&[EXCHANGES])),
    );
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    for _ in 0..2 {
        assert!(
            runner
                .run(&call, email(&catalog, "nobody.example.com"))
                .await
                .is_ok()
        );
    }
    let refused = runner
        .run(&call, email(&catalog, "nobody.example.com"))
        .await
        .unwrap_err();
    assert_eq!(
        (refused.code.as_ref(), refused.wait_seconds),
        (TOO_MANY_REQUESTS, Some(1))
    );
}

/// The error of a run whose only call gets this answer.
async fn error_of(answer: Value) -> CallError {
    let exchanges = json!({
        "about": "A made-up service with one answer.",
        "exchanges": [{ "name": "only", "request": { "url": "https://api.alpha.test/v2/email/example.com" }, "answer": answer }]
    });
    let recorded = Recorded::from_files(&[&exchanges.to_string()]);
    let runner = runner(Arc::new(Still), Arc::new(recorded));
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    let run = runner.run(&call, email(&made_up(), "example.com")).await;
    run.unwrap_err()
}

#[tokio::test]
async fn only_four_answers_say_that_nothing_was_taken() {
    let known = [
        (425, TOO_MANY_REQUESTS),
        (429, TOO_MANY_REQUESTS),
        (503, BUSY),
        (529, BUSY),
        (401, KEY_REFUSED),
        (422, INPUT_REFUSED),
        (418, PROVIDER_FAILED),
    ];
    let unknown = [408, 500, 501, 502, 504, 520, 524, 599, 304].map(|status| (status, UNKNOWN));
    for (status, code) in known.into_iter().chain(unknown) {
        let error = error_of(json!({ "status": status, "json": { "message": "Sorry." } })).await;
        assert_eq!(error.code, code, "{status}: {error:?}");
    }
}

#[tokio::test]
async fn a_call_that_reached_nobody_is_told_apart_from_a_lost_answer() {
    for reason in [
        "name_not_found",
        "name_not_resolved",
        "connection_refused",
        "connection_timed_out",
        "certificate_expired",
    ] {
        let error = error_of(json!({ "reason": reason })).await;
        assert_eq!(error.code, NOT_REACHED, "{reason}: {error:?}");
    }
    for reason in ["timed_out", "connection_closed", "other"] {
        let error = error_of(json!({ "reason": reason })).await;
        assert_eq!(error.code, UNKNOWN, "{reason}: {error:?}");
    }
    let error = error_of(json!({ "reason": "too_large" })).await;
    assert_eq!(error.code, BROKEN_ANSWER, "{error:?}");
    let error = error_of(json!({ "reason": "host_not_granted" })).await;
    assert_eq!(error.code, REFUSED, "the call was not made: {error:?}");
}

const LED_ON: &str = r#"{
  "about": "A made-up service that leads its answers on.",
  "exchanges": [
    { "name": "moved", "request": { "url": "https://api.alpha.test/v2/email/example.com" },
      "answer": { "status": 303, "headers": { "Location": "/v2/results/1" } } },
    { "name": "result", "request": { "url": "https://api.alpha.test/v2/results/1" },
      "answer": { "reason": "connection_refused" } }
  ]
}"#;

#[tokio::test]
async fn a_result_that_is_not_reached_after_the_call_was_taken_leaves_the_outcome_unknown() {
    let recorded = Arc::new(Recorded::from_files(&[LED_ON]));
    let runner = runner(Arc::new(Still), Arc::clone(&recorded));
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    let run = runner.run(&call, email(&made_up(), "example.com")).await;
    let error = run.unwrap_err();
    assert_eq!(recorded.asked().len(), 2);
    assert_eq!(error.code, UNKNOWN, "{error:?}");
}

/// A question about the work of `gamma`, whose service takes this many calls a second.
fn question(per_second: f64) -> PollRequest {
    let catalog = made_up();
    let mut run = request(&catalog, "gamma.list-build", json!({ "trade": "bakery" }));
    run.provider.pace = serde_json::from_value(json!({ "perSecond": per_second })).unwrap();
    PollRequest {
        run,
        work: "list 1".to_owned(),
    }
}

#[tokio::test]
async fn the_result_of_work_is_fetched_when_the_pace_of_the_service_has_room_for_it() {
    let recorded = Arc::new(Recorded::from_files(&[EXCHANGES]));
    let runner = runner(Arc::new(SystemClock), Arc::clone(&recorded));
    let [workspace, _] = two_workspaces();
    let mut call = call_in(&workspace);
    call.deadline = SystemClock.now() + Duration::seconds(30);
    let answered = runner.poll(&call, question(1.0)).await.unwrap();
    let rows = json!([{ "name": "Roe Bakery", "domain": "roe.example.com" }]);
    let Outcome::Found(Found { job, .. }) = answered.outcome else {
        panic!("{answered:?}");
    };
    assert_eq!((job, answered.calls), (Some(rows), 2));
}

const FAILED_WORK: &str = r#"{
  "about": "A made-up service whose work fails.",
  "exchanges": [
    { "name": "poll", "request": { "url": "https://gamma.test/lists/list%201" },
      "answer": { "json": { "state": "failed" } } }
  ]
}"#;

#[tokio::test]
async fn only_the_service_itself_says_that_its_work_failed() {
    let failed = runner(
        Arc::new(Still),
        Arc::new(Recorded::from_files(&[FAILED_WORK])),
    );
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    let error = failed.poll(&call, question(5.0)).await.unwrap_err();
    assert_eq!(error.code, WORK_FAILED, "{error:?}");
    let lost = FAILED_WORK.replace(r#""json": { "state": "failed" }"#, r#""status": 502"#);
    let lost = runner(Arc::new(Still), Arc::new(Recorded::from_files(&[&lost])));
    let error = lost.poll(&call, question(5.0)).await.unwrap_err();
    assert_ne!(error.code, WORK_FAILED, "{error:?}");
}

#[tokio::test]
async fn work_that_found_nothing_costs_what_its_price_says() {
    let gone = FAILED_WORK.replace(r#""json": { "state": "failed" }"#, r#""status": 404"#);
    let runner = runner(Arc::new(Still), Arc::new(Recorded::from_files(&[&gone])));
    let mut asked = question(5.0);
    asked.run.tool.answer.empty_status = vec![404];
    let price = &mut asked.run.tool.price.0[0];
    price.per = Per::Call;
    price.amount = Some(1.0);
    price.unit = Some("call".to_owned());
    price.usd = Some(0.05);
    let [workspace, _] = two_workspaces();
    let answered = runner.poll(&call_in(&workspace), asked).await.unwrap();
    let ended = (answered.outcome, answered.cost.usd);
    assert_eq!(ended, (Outcome::Nothing, Some(0.05)));
}

#[test]
fn it_registers_what_its_manifest_says() {
    assert_eq!(
        registration_problems(&ToolsHttp::default()),
        Vec::<String>::new()
    );
    assert!(!ToolsHttp::default().manifest().fake);
}

const SOCIAL: &str = "kind: provider
version: 1
id: social
title: Social
about: A network of many servers, each with the same API.
home: https://social.example
docs: https://social.example/docs
areas: [social]
origin: ${access.server}
access:
  way: key
  fields:
    - { id: server, label: Server address, secret: false, format: origin }
    - { id: apiToken, label: Access token, secret: true, optional: true }
  send: { header: Authorization, as: \"Bearer ${apiToken}\" }
terms: { resale: unclear, source: https://social.example/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

const SOCIAL_TAGS: &str = "kind: tool
version: 1
id: social.tags
title: Trending tags of a server
about: The tags people use most on the server now.
effect: read
input: { type: object, properties: {} }
gives: one
output: { type: object, required: [name], properties: { name: { type: string } } }
request: { method: GET, path: /api/v1/trends/tags }
answer: { form: json, job: { name: name } }
price: { per: free, source: https://social.example/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

const SOCIAL_EXCHANGES: &str = r#"{
  "about": "A server a person runs.",
  "exchanges": [
    { "name": "tags", "request": { "url": "https://social.example/api/v1/trends/tags" },
      "answer": { "json": { "name": "bakery" } } }
  ]
}"#;

#[tokio::test]
async fn a_server_a_person_connected_is_called_without_a_key_it_may_leave_out() {
    let files = [
        ("providers/social/provider.yaml", SOCIAL),
        ("providers/social/tools/tags.yaml", SOCIAL_TAGS),
    ];
    let files = files.map(|(path, text)| (path.to_owned(), text.to_owned()));
    let (catalog, problems) = read_files(files);
    assert_eq!(problems, Vec::<Problem>::new());
    let recorded = Arc::new(Recorded::from_files(&[SOCIAL_EXCHANGES]));
    let runner = HttpRunner::new(
        Arc::clone(&recorded) as _,
        Arc::new(Still),
        Arc::new(Pace::default()),
        BTreeMap::new(),
    );
    let [workspace, _] = two_workspaces();
    let mut asked = request(&catalog, "social.tags", json!({}));
    let unconnected = runner.run(&call_in(&workspace), asked.clone()).await;
    assert_eq!(unconnected.unwrap_err().code, REFUSED, "no server, no call");
    let open = json!({ "server": "https://social.example" });
    asked.open = serde_json::from_value(open).unwrap();
    let answered = runner.run(&call_in(&workspace), asked).await;
    assert!(answered.is_ok(), "{answered:?}");
    let calls = recorded.asked();
    let hosts: Vec<&str> = calls
        .iter()
        .map(|one| one.url.host_str().unwrap_or_default())
        .collect();
    assert_eq!(hosts, ["social.example"]);
    let mut names = calls[0]
        .headers
        .iter()
        .map(|(name, _)| name.to_ascii_lowercase());
    assert!(
        !names.any(|name| name == "authorization"),
        "no key goes along"
    );
}
