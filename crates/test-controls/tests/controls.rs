// SPDX-License-Identifier: Apache-2.0
//! A schedule under a clock that a test moves over the network.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::secret::Secret;
use ever_pinler_test_controls::{ControlledClock, DueWork, TestControls};
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};
use tokio::sync::Notify;
use tower::ServiceExt as _;

const KEY: &str = "made-up-secret";

/// Runs every two weeks, and once when it missed several turns.
struct Schedule {
    clock: Arc<ControlledClock>,
    next: Mutex<OffsetDateTime>,
    runs: AtomicUsize,
}

#[async_trait]
impl DueWork for Schedule {
    fn name(&self) -> &'static str {
        "schedules"
    }

    async fn run_due(&self) -> Result<Vec<String>, String> {
        let now = self.clock.now();
        let mut next = self.next.lock().expect("the next turn");
        if now < *next {
            return Ok(Vec::new());
        }
        *next = now + Duration::weeks(2);
        self.runs.fetch_add(1, Ordering::SeqCst);
        Ok(vec!["fortnightly".to_owned()])
    }
}

/// Work that ends when the test allows it.
#[derive(Default)]
struct Held {
    begun: Notify,
    allowed: Notify,
    ended: AtomicBool,
}

#[async_trait]
impl DueWork for Held {
    fn name(&self) -> &'static str {
        "jobs"
    }

    async fn run_due(&self) -> Result<Vec<String>, String> {
        if self.ended.load(Ordering::SeqCst) {
            return Ok(Vec::new());
        }
        self.begun.notify_one();
        self.allowed.notified().await;
        self.ended.store(true, Ordering::SeqCst);
        Ok(vec!["held".to_owned()])
    }
}

struct Broken;

#[async_trait]
impl DueWork for Broken {
    fn name(&self) -> &'static str {
        "jobs"
    }

    async fn run_due(&self) -> Result<Vec<String>, String> {
        Err("the database is away".to_owned())
    }
}

fn controls(clock: &Arc<ControlledClock>, due: Vec<Arc<dyn DueWork>>) -> Router {
    let controls = TestControls::new(Secret::new(KEY), clock.clone());
    let controls = due.into_iter().fold(controls, TestControls::with);
    controls.router()
}

fn request(path: &str, key: &str, body: &Value) -> Request<Body> {
    let request = Request::post(path)
        .header("authorization", format!("Bearer {key}"))
        .header("content-type", "application/json");
    request
        .body(Body::from(body.to_string()))
        .expect("a request")
}

async fn send(router: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let answer = router.clone().oneshot(request).await.expect("an answer");
    let status = answer.status();
    let body = to_bytes(answer.into_body(), 100_000).await.expect("a body");
    (status, serde_json::from_slice(&body).expect("JSON"))
}

async fn post(router: &Router, path: &str, body: Value) -> (StatusCode, Value) {
    send(router, request(path, KEY, &body)).await
}

#[tokio::test]
async fn a_schedule_becomes_due_only_after_the_clock_moved() {
    let clock = Arc::new(ControlledClock::default());
    let start = "2027-01-04T09:00:00Z";
    clock
        .set(Some(time::macros::datetime!(2027-01-04 09:00 UTC)), false)
        .expect("a time");
    let schedule = Arc::new(Schedule {
        clock: clock.clone(),
        next: Mutex::new(clock.now() + Duration::weeks(2)),
        runs: AtomicUsize::new(0),
    });
    let router = controls(&clock, vec![schedule.clone()]);
    let none = json!({ "ran": { "schedules": 0 }, "names": { "schedules": [] } });
    let none = (StatusCode::OK, none);
    let once = json!({ "ran": { "schedules": 1 }, "names": { "schedules": ["fortnightly"] } });
    let once = (StatusCode::OK, once);

    let set = post(&router, "/set-clock", json!({ "now": start })).await;
    assert_eq!(
        set,
        (StatusCode::OK, json!({ "now": start, "runs": false }))
    );
    assert_eq!(post(&router, "/run-due", json!({})).await, none);

    let almost = json!({ "seconds": 14 * 86_400 - 1 });
    let moved = post(&router, "/advance", almost).await;
    assert_eq!(moved.1["now"], "2027-01-18T08:59:59Z");
    assert_eq!(post(&router, "/run-due", json!({})).await, none);
    post(&router, "/advance", json!({ "seconds": 1 })).await;
    assert_eq!(post(&router, "/run-due", json!({})).await, once);
    assert_eq!(post(&router, "/run-due", json!({})).await, none);

    post(&router, "/advance", json!({ "seconds": 300 * 86_400 })).await;
    assert_eq!(post(&router, "/run-due", json!({})).await, once);
    assert_eq!(schedule.runs.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn nobody_moves_the_clock_without_the_secret() {
    let clock = Arc::new(ControlledClock::default());
    let router = controls(&clock, Vec::new());
    for path in ["/set-clock", "/advance", "/run-due"] {
        for key in ["", "made-up", "made-up-secret-and-more"] {
            let body = json!({ "seconds": 60 });
            let (status, problem) = send(&router, request(path, key, &body)).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{path} with {key:?}");
            assert_eq!(problem["code"], "credential_required");
        }
        let bare = Request::post(path).body(Body::empty()).expect("a request");
        assert_eq!(send(&router, bare).await.0, StatusCode::UNAUTHORIZED);
    }
    assert!(clock.shown().runs, "nothing moved");

    let empty = TestControls::new(Secret::new(""), clock.clone()).router();
    let refused = send(&empty, request("/advance", "", &json!({ "seconds": 60 }))).await;
    assert_eq!(refused.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_time_that_makes_no_sense_is_refused() {
    let clock = Arc::new(ControlledClock::default());
    let router = controls(&clock, Vec::new());
    for (path, body) in [
        ("/set-clock", json!({ "now": "tomorrow" })),
        ("/set-clock", json!({ "now": "9999-12-31T00:00:00Z" })),
        ("/set-clock", json!({ "time": "2027-01-04T09:00:00Z" })),
        ("/advance", json!({})),
        ("/advance", json!({ "seconds": -1 })),
        ("/advance", json!({ "seconds": i64::MAX })),
    ] {
        let (status, problem) = post(&router, path, body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path} {body}: {problem}");
    }
    assert!(clock.shown().runs, "nothing moved");
}

#[tokio::test]
async fn work_goes_on_when_the_test_hangs_up_and_the_next_call_waits_for_it() {
    let clock = Arc::new(ControlledClock::default());
    let held = Arc::new(Held::default());
    let router = controls(&clock, vec![held.clone()]);
    let first = tokio::spawn({
        let router = router.clone();
        async move { post(&router, "/run-due", json!({})).await }
    });
    held.begun.notified().await;
    first.abort();

    let second = tokio::spawn(async move { post(&router, "/run-due", json!({})).await });
    tokio::task::yield_now().await;
    assert!(!second.is_finished(), "the work still runs");
    held.allowed.notify_one();
    let answer = second.await.expect("an answer");
    let nothing = json!({ "ran": { "jobs": 0 }, "names": { "jobs": [] } });
    assert_eq!(answer, (StatusCode::OK, nothing));
    assert!(held.ended.load(Ordering::SeqCst));
}

#[tokio::test]
async fn a_test_reads_why_the_work_could_not_run() {
    let clock = Arc::new(ControlledClock::default());
    let router = controls(&clock, vec![Arc::new(Broken)]);
    let (status, problem) = post(&router, "/run-due", json!({})).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(problem["message"], "jobs: the database is away");
}
