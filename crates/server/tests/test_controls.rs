// SPDX-License-Identifier: Apache-2.0
//! A server that was built for tests: it shows the time a test sets, and works when the test says so.
#![cfg(feature = "test-controls")]
#![expect(
    clippy::expect_used,
    unreachable_pub,
    dead_code,
    reason = "a test stops where it fails, and the example module does more than this test asks for"
)]

mod common;
#[path = "../../module-api/tests/example_module/store.rs"]
mod store;
#[path = "../../module-api/tests/example_module/words.rs"]
mod words;

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Body;
use axum::http::request::Parts;
use axum::http::{Request, StatusCode};
use ever_pinler_auth::CredentialProvider;
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::async_trait;
use ever_pinler_core::env::Env;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_module_api::Module as _;
use ever_pinler_plugin_host::{Registry, migration_set};
use ever_pinler_server::{Config, Role, Running, ServerParts, StartError, product, start};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};

use crate::common::{OPERATOR_KEYS, config, private, send};
use crate::words::WordsModule;

const SECRET: (&str, &str) = ("PINLER_TEST_CONTROLS_SECRET", "made-up-secret");
const DAY: i64 = 86_400;

/// Takes every caller for the operator of the first workspace.
struct Anybody;

#[async_trait]
impl CredentialProvider for Anybody {
    async fn resolve(&self, _: &Parts, _: &CredentialNeed) -> Result<Option<Principal>, Problem> {
        let [first, _] = two_workspaces();
        Ok(Some(operator_of(&first)))
    }
}

async fn database() -> TestDatabase {
    let words = WordsModule.migrations().expect("the tables of the module");
    TestDatabase::migrated([migration_set(), words]).await
}

/// Answers requests, has a private address, and takes no work by itself.
fn answers_only(database: &TestDatabase) -> Config {
    let mut config = config(&[("PINLER_ROLES", "api")]);
    config.database = Some(database.settings());
    config.listen.private = Some(private());
    config
}

/// The parts as the program makes them, with the keys of its operator.
async fn signing_in(
    config: &Config,
    variables: &[(&str, &str)],
) -> Result<ServerParts, StartError> {
    let pairs = variables.iter().chain([&OPERATOR_KEYS]);
    let pairs = pairs.map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
    let env: Env<HashMap<String, String>> = Env::from_source(pairs.collect());
    let registry = Registry::default().module(WordsModule);
    product(config, &env, &registry).await
}

async fn parts(config: &Config, variables: &[(&str, &str)]) -> Result<ServerParts, StartError> {
    let parts = signing_in(config, variables).await?;
    Ok(ServerParts {
        credentials: Arc::new(Anybody),
        ..parts
    })
}

/// Sends a command of the test and reads the answer, which has to be a good one.
async fn tell(server: &Running, path: &str, body: Value) -> Value {
    let at = server.private_address().expect("a private address");
    let request = Request::post(path)
        .header("authorization", "Bearer made-up-secret")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()));
    let answer = send(at, request.expect("a request")).await;
    assert_eq!(answer.status, StatusCode::OK, "{path}: {}", answer.text);
    serde_json::from_str(&answer.text).expect("an answer in JSON")
}

async fn advance(server: &Running, seconds: i64) {
    tell(server, "/advance", json!({ "seconds": seconds })).await;
}

/// A task of the host that runs once a day. Others run more often, so a test counts only its own.
const DAILY: &str = "host/forget-jobs";

/// The tasks one run of what is due ran, by name.
async fn tasks_ran(server: &Running) -> Vec<String> {
    let answer = tell(server, "/run-due", json!({})).await;
    let names = answer["names"]["tasks"].as_array().expect("the names");
    let names = names
        .iter()
        .map(|name| name.as_str().expect("a name").to_owned());
    names.collect()
}

fn times(names: &[String], wanted: &str) -> usize {
    names.iter().filter(|name| *name == wanted).count()
}

async fn ran(server: &Running, part: &str) -> u64 {
    let answer = tell(server, "/run-due", json!({})).await;
    answer["ran"][part].as_u64().expect("a number")
}

#[tokio::test]
async fn a_task_becomes_due_only_after_the_clock_moved() {
    let database = database().await;
    let config = answers_only(&database);
    let parts = parts(&config, &[SECRET]).await;
    let clock = parts.as_ref().expect("a sound build").clock.clone();
    let server = start(&config, parts.expect("a sound build")).await;
    let server = server.expect("a server");

    let monday = json!({ "now": "2027-01-04T09:00:00Z" });
    tell(&server, "/set-clock", monday).await;
    assert_eq!(clock.now(), time::macros::datetime!(2027-01-04 09:00 UTC));
    let first = tasks_ran(&server).await;
    assert_eq!(times(&first, DAILY), 1, "due at the first start: {first:?}");
    assert_eq!(times(&tasks_ran(&server).await, DAILY), 0);

    advance(&server, DAY - 1).await;
    assert_eq!(times(&tasks_ran(&server).await, DAILY), 0);
    advance(&server, 1).await;
    assert_eq!(times(&tasks_ran(&server).await, DAILY), 1);
    advance(&server, 10 * DAY).await;
    let missed = tasks_ran(&server).await;
    assert_eq!(times(&missed, DAILY), 1, "once after ten missed days");
    assert!(server.stop().await);
}

#[tokio::test]
async fn everything_a_request_left_to_do_is_done_when_the_call_answers() {
    let database = database().await;
    let config = answers_only(&database);
    let parts = parts(&config, &[SECRET]).await;
    let server = start(&config, parts.expect("a sound build")).await;
    let server = server.expect("a server");
    let api = server.address(Role::Api).expect("an address");

    let request = Request::post("/v1/words").header("content-type", "application/json");
    let request = request.body(Body::from(r#"{"text":"pinboard"}"#));
    let added = send(api, request.expect("a request")).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);

    // The request wrote an event, its consumer queues a second job, and that one measures the word.
    assert_eq!(ran(&server, "jobs").await, 2);
    let words = common::get(api, "/v1/words").await;
    let words: Value = serde_json::from_str(&words.text).expect("an answer in JSON");
    assert_eq!(words[0]["length"], 8);
    assert_eq!(ran(&server, "jobs").await, 0);
    assert!(server.stop().await);
}

/// A demo never asks another service, so what a job of a module might ask waits there. Events still arrive, and the job
/// is not lost: a server that is no demo any more does it.
#[tokio::test]
async fn a_demo_leaves_the_jobs_of_the_modules_in_their_queue() {
    let database = database().await;
    let config = answers_only(&database);
    let demo = [
        SECRET,
        ("PINLER_DEMO", "true"),
        (
            "PINLER_DEMO_SECRET",
            "made-up-demo-secret-of-the-golden-files-0",
        ),
    ];
    let of_demo = parts(&config, &demo).await.expect("a sound build");
    let server = start(&config, of_demo).await.expect("a server");
    let api = server.address(Role::Api).expect("an address");
    let request = Request::post("/v1/words").header("content-type", "application/json");
    let request = request.body(Body::from(r#"{"text":"pinboard"}"#));
    let added = send(api, request.expect("a request")).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
    assert_eq!(ran(&server, "jobs").await, 1, "the event and nothing else");
    let words = common::get(api, "/v1/words").await;
    let words: Value = serde_json::from_str(&words.text).expect("an answer in JSON");
    assert_eq!(words[0]["length"], Value::Null, "nobody measured it");
    assert!(server.stop().await);

    let without = parts(&config, &[SECRET]).await.expect("a sound build");
    let server = start(&config, without).await.expect("a server");
    assert_eq!(ran(&server, "jobs").await, 1, "the job that waited");
    assert!(server.stop().await);
}

/// The answer of the probe of the guard to this credential.
async fn probed(server: &Running, request: &str, key: Option<&str>) -> (StatusCode, Value) {
    let (method, name) = request.split_once(' ').expect("a method and a name");
    let path = format!("/v1/test/probe/{name}");
    let mut request = Request::builder().method(method).uri(path);
    if let Some(key) = key {
        request = request.header("authorization", format!("Bearer {key}"));
    }
    let api = server.address(Role::Api).expect("an address");
    let answer = send(api, request.body(Body::empty()).expect("a request")).await;
    let body = serde_json::from_str(&answer.text).expect("an answer in JSON");
    (answer.status, body)
}

#[tokio::test]
async fn the_probe_answers_with_the_caller_the_guard_let_through() {
    let database = database().await;
    let config = answers_only(&database);
    let parts = signing_in(&config, &[SECRET]).await.expect("a sound build");
    let server = start(&config, parts).await.expect("a server");
    let key = Some("made-up-operator-key-of-the-server-tests-0");
    for request in [
        "GET read",
        "POST read-owners",
        "GET demo-account",
        "POST free-plain",
    ] {
        let (status, seen) = probed(&server, request, key).await;
        assert_eq!(status, StatusCode::OK, "{request}: {seen}");
        assert_eq!(
            (&seen["caller"], &seen["workspace"]),
            (&json!("operator_key"), &json!("acme"))
        );
    }
    let (status, nobody) = probed(&server, "GET free-read", None).await;
    assert_eq!((status, &nobody["caller"]), (StatusCode::OK, &Value::Null));
    let (status, refused) = probed(&server, "GET plain", None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{refused}");
    let wrong = Some("made-up-key-that-nobody-set-for-this-server");
    let (status, _) = probed(&server, "GET free-plain", wrong).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(server.stop().await);
}

#[tokio::test]
async fn without_a_secret_a_test_build_is_an_ordinary_server() {
    let database = database().await;
    let config = answers_only(&database);
    let parts = parts(&config, &[]).await;
    let server = start(&config, parts.expect("a sound build")).await;
    let server = server.expect("a server");
    let at = server.private_address().expect("a private address");
    let request = Request::post("/run-due").body(Body::empty());
    let answer = send(at, request.expect("a request")).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    server.stop().await;
}

#[tokio::test]
async fn controls_without_an_address_stop_the_start() {
    let database = database().await;
    let mut config = config(&[]);
    config.database = Some(database.settings());
    let refused = parts(&config, &[SECRET]).await;
    let refused = refused.expect_err("a refusal").to_string();
    assert!(refused.contains("PINLER_PRIVATE_PORT"), "{refused}");
    assert!(!refused.contains(SECRET.1), "{refused}");
}
