// SPDX-License-Identifier: Apache-2.0
//! Requests that are sent twice, against a database.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::{Response, StatusCode};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::IntoResponse;
use axum::routing::post;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Probe, TestDatabase};
use ever_pinler_db::{Db, DbErr, TenantTxn};
use ever_pinler_http::{
    ApiResult, KeyedRequest, Once, RequestKey, SentKey, forget_request_keys, read_request_key,
    request_key_migrations, unclaimed_request_key,
};
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use futures_util::future::join_all;
use serde_json::{Value, json};
use time::Duration;
use tower::ServiceExt as _;

#[derive(Clone)]
struct Notes {
    db: Db,
    written: Arc<AtomicU32>,
    rule: RequestKey,
}

impl Notes {
    fn new(db: Db) -> Self {
        Self {
            db,
            written: Arc::default(),
            rule: RequestKey::StoredAnswer { required: false },
        }
    }

    fn app(&self) -> Router {
        Router::new()
            .route("/notes", post(add_note))
            .route("/broken", post(break_off))
            .route("/careless", post(async || "written"))
            .route(
                "/recorded",
                post(async |SentKey(key): SentKey| key.unwrap_or_default()),
            )
            .layer(from_fn_with_state(self.clone(), read_key))
            .with_state(self.clone())
    }

    async fn txn(&self) -> Result<TenantTxn, DbErr> {
        let [acme, _] = two_workspaces();
        let scope = TenantScope::for_workspace(acme.id);
        self.db.tenant_txn(&scope).await
    }
}

/// What the guard does around a handler.
async fn read_key(State(notes): State<Notes>, request: Request, next: Next) -> Response<Body> {
    let (mut parts, body) = request.into_parts();
    let body = match read_request_key(notes.rule, "addNote", &mut parts, body).await {
        Ok(body) => body,
        Err(refused) => return refused.into_response(),
    };
    let keyed = KeyedRequest::of(&parts);
    let mut answer = next.run(Request::from_parts(parts, body)).await;
    if let Some(complaint) = unclaimed_request_key(keyed.as_ref()) {
        let complaint = complaint.parse().expect("a header");
        answer.headers_mut().insert("x-complaint", complaint);
    }
    answer
}

async fn add_note(State(notes): State<Notes>, once: Once) -> ApiResult<Response<Body>> {
    let txn = notes.txn().await?;
    if let Some(answer) = once.earlier(&txn, TEST_NOW).await? {
        return Ok(answer);
    }
    let number = notes.written.fetch_add(1, Ordering::SeqCst);
    let note = json!({ "number": number, "secret": "shown once" });
    once.keep_without(txn, StatusCode::CREATED, &note, &["secret"])
        .await
}

async fn break_off(State(notes): State<Notes>, once: Once) -> ApiResult<Response<Body>> {
    let txn = notes.txn().await?;
    once.earlier(&txn, TEST_NOW).await?;
    Err(Problem::conflict("full", "There is no room.").into())
}

#[derive(Debug, PartialEq)]
struct Answer {
    status: StatusCode,
    replayed: bool,
    body: Value,
}

async fn send(app: &Router, path: &str, key: Option<&str>, body: &str) -> Answer {
    let mut request = Request::post(path);
    if let Some(key) = key {
        request = request.header("idempotency-key", key);
    }
    let request = request.body(Body::from(body.to_owned()));
    let request = request.expect("a request");
    let answer = app.clone().oneshot(request).await.expect("an answer");
    let status = answer.status();
    let replayed = answer.headers().contains_key("idempotency-replayed");
    let body = to_bytes(answer.into_body(), 10_000).await.expect("a body");
    Answer {
        status,
        replayed,
        body: serde_json::from_slice(&body).unwrap_or(Value::Null),
    }
}

async fn notes() -> (TestDatabase, Notes) {
    let database = TestDatabase::migrated([request_key_migrations()]).await;
    let notes = Notes::new(database.app().await);
    (database, notes)
}

#[tokio::test]
async fn the_second_request_gets_the_first_answer_without_its_secrets() {
    let (_database, notes) = notes().await;
    let app = notes.app();
    let first = send(&app, "/notes", Some("a-1"), r#"{"a":1,"b":2}"#).await;
    assert_eq!(first.status, StatusCode::CREATED);
    assert_eq!(first.body, json!({ "number": 0, "secret": "shown once" }));
    assert!(!first.replayed);

    let second = send(&app, "/notes", Some("a-1"), r#"{ "b": 2, "a": 1 }"#).await;
    assert_eq!(second.status, StatusCode::CREATED);
    assert_eq!(second.body, json!({ "number": 0 }));
    assert!(second.replayed);
    assert_eq!(notes.written.load(Ordering::SeqCst), 1);

    let other = send(&app, "/notes", Some("a-1"), r#"{"a":2}"#).await;
    assert_eq!(other.status, StatusCode::CONFLICT);
    let sentence = "This idempotency key belongs to another request.";
    assert_eq!(other.body["message"], sentence);
}

#[tokio::test]
async fn twenty_requests_at_once_write_once() {
    let (_database, notes) = notes().await;
    let app = notes.app();
    let sent = (0..20).map(|_| send(&app, "/notes", Some("burst"), "{}"));
    let answers = join_all(sent).await;
    assert_eq!(notes.written.load(Ordering::SeqCst), 1);
    assert!(
        answers
            .iter()
            .all(|answer| answer.status == StatusCode::CREATED)
    );
    assert!(answers.iter().all(|answer| answer.body["number"] == 0));
    assert_eq!(answers.iter().filter(|answer| !answer.replayed).count(), 1);
}

#[tokio::test]
async fn a_request_that_failed_may_be_sent_again() {
    let (_database, notes) = notes().await;
    let app = notes.app();
    let failed = send(&app, "/broken", Some("again"), "{}").await;
    assert_eq!(failed.status, StatusCode::CONFLICT);
    assert_eq!(failed.body["code"], "full");
    let failed = send(&app, "/broken", Some("again"), "{}").await;
    assert_eq!(failed.body["code"], "full");
}

#[tokio::test]
async fn without_a_key_every_request_writes() {
    let (_database, notes) = notes().await;
    let app = notes.app();
    for number in 0..2 {
        let answer = send(&app, "/notes", None, "{}").await;
        assert_eq!(answer.body["number"], number);
    }
    for wrong in ["", "a b", "a/b", &"x".repeat(161)] {
        let refused = send(&app, "/notes", Some(wrong), "{}").await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{wrong}");
        assert_eq!(refused.body["message"], "Invalid Idempotency-Key.");
    }
    let strict = Notes {
        rule: RequestKey::StoredAnswer { required: true },
        ..notes
    };
    let refused = send(&strict.app(), "/notes", None, "{}").await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_handler_that_forgets_its_key_is_found() {
    let (_database, notes) = notes().await;
    let request = |path: &str| {
        let request = Request::post(path).header("idempotency-key", "a-1");
        request.body(Body::empty()).expect("a request")
    };
    let careless = notes.app().oneshot(request("/careless")).await;
    let careless = careless.expect("an answer");
    assert!(careless.headers().contains_key("x-complaint"));
    let careful = notes.app().oneshot(request("/notes")).await;
    assert!(
        !careful
            .expect("an answer")
            .headers()
            .contains_key("x-complaint")
    );

    let recorded = Notes {
        rule: RequestKey::RecordAnswers { required: true },
        ..notes
    };
    let answer = recorded.app().oneshot(request("/recorded")).await;
    let answer = answer.expect("an answer");
    assert!(!answer.headers().contains_key("x-complaint"));
    let body = to_bytes(answer.into_body(), 100).await.expect("a body");
    assert_eq!(body, "a-1");
}

#[tokio::test]
async fn old_keys_are_forgotten() {
    let (database, notes) = notes().await;
    let app = notes.app();
    send(&app, "/notes", Some("old"), "{}").await;
    let owner = database.owner().await;
    for (before, forgotten) in [(TEST_NOW, 0), (TEST_NOW + Duration::days(30), 1)] {
        let txn = owner.txn().await.expect("a transaction");
        let count = forget_request_keys(&txn, before).await;
        assert_eq!(count.expect("a count"), forgotten);
        txn.commit().await.expect("kept");
    }
}

#[tokio::test]
async fn a_key_of_one_workspace_means_nothing_in_another() {
    let database = TestDatabase::migrated([request_key_migrations()]).await;
    let write = async |txn: &TenantTxn| {
        let (mut parts, body) = Request::post("/notes")
            .header("idempotency-key", "shared")
            .body(Body::from("{}"))
            .expect("a request")
            .into_parts();
        let rule = RequestKey::StoredAnswer { required: true };
        let read = read_request_key(rule, "addNote", &mut parts, body).await;
        assert!(read.is_ok(), "a key");
        let once = extract(&mut parts).await;
        let earlier = once.earlier(txn, TEST_NOW).await;
        assert!(
            earlier.expect("no problem").is_none(),
            "a key of somebody else"
        );
        Ok(())
    };
    let probe = Probe::start(&database, write).await;
    probe.expect("two workspaces that know nothing of each other");
}

async fn extract(parts: &mut axum::http::request::Parts) -> Once {
    let once = <Once as axum::extract::FromRequestParts<()>>::from_request_parts(parts, &());
    once.await.expect("it is always there")
}
