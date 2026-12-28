// SPDX-License-Identifier: Apache-2.0
//! Delivery to a channel outside of Pinler, on a real database with a set clock: the channel the operator listed and
//! granted, at least once with one receipt, three attempts, a refusal, a paused rule and a grant withdrawn, and "try
//! again" after a failure.

use std::collections::HashMap;
use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_alert_sink_api::testing::fake::{FakeSink, ID, NextAnswer};
use ever_pinler_alert_sink_api::{AlertDelivery, AlertSink, Receipt};
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::env::Env;
use ever_pinler_jobs::{Job, JobEnd, JobError};
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{ATTEMPTS, event_of};
use crate::http::tests::{Server, server_with};
use crate::raise::tests::{PROJECT, acme, envelope, failed};
use crate::settings::{GRANTS, MODULES, variables};
use crate::tables::{Delivery, entry};

/// The fake as the operator lists it, with these channels granted to the first workspace by its name.
fn listed_and_granted(fake: &FakeSink, grants: &[&str]) -> impl FnOnce(TestHost) -> TestHost {
    let [acme, _] = two_workspaces();
    let grants = json!({ acme.name.to_string(): grants }).to_string();
    let values = HashMap::from([
        (
            MODULES.to_owned(),
            "@ever-pinler/alert-sink-fake".to_owned(),
        ),
        (GRANTS.to_owned(), grants),
    ]);
    let env = Env::from_source(values)
        .declared(&variables())
        .expect("both variables");
    let sink: Arc<dyn AlertSink> = Arc::new(fake.clone());
    move |host| host.offer::<dyn AlertSink>(sink).env(env)
}

fn fake() -> FakeSink {
    FakeSink::new(Arc::new(FixedClock::at(TEST_NOW)))
}

async fn granted_server(fake: &FakeSink) -> Server {
    server_with(listed_and_granted(fake, &[ID])).await
}

impl Server {
    async fn rule_on(&self, channel: &str) -> (StatusCode, Value) {
        let body = json!({ "trigger": "run-failed", "sinkId": channel });
        let path = format!("/v1/projects/{PROJECT}/alert-rules");
        self.send(Method::POST, &path, Some(body)).await
    }

    /// A failed run raises one alert for the rule on the fake; its job is the last one queued.
    async fn raised(&self) -> (entry::Model, Job) {
        let (status, _) = self.rule_on(ID).await;
        assert_eq!(status, StatusCode::OK);
        let event = envelope(0xE1, Some(acme()), &failed(0x501));
        self.raise(&event).await.expect("raised");
        let alerts = self.alerts().await;
        assert_eq!(alerts.len(), 1, "{alerts:?}");
        let jobs = self.host.jobs();
        (alerts[0].clone(), jobs.last().cloned().expect("a job"))
    }

    async fn deliver(&self, job: &Job, attempt: u32) -> Result<(), JobError> {
        let cx = self.host.context(&self.module);
        let declared = self.module.jobs();
        let job = Job {
            attempt,
            ..job.clone()
        };
        declared[0].handler.run(&cx, &job).await
    }

    async fn end(&self, job: &Job, end: JobEnd) {
        let cx = self.host.context(&self.module);
        let declared = self.module.jobs();
        declared[0]
            .handler
            .ended(&cx, job, &end)
            .await
            .expect("written down");
    }

    async fn only_alert(&self) -> entry::Model {
        self.alerts().await.remove(0)
    }
}

#[tokio::test]
async fn a_granted_channel_stands_after_the_inbox_and_takes_rules() {
    let fake = fake();
    let server = granted_server(&fake).await;
    let path = format!("/v1/projects/{PROJECT}/alert-sinks");
    let (status, sinks) = server.send(Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK);
    let ids: Vec<&str> = sinks
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|one| one["id"].as_str())
        .collect();
    assert_eq!(ids, ["inbox", ID]);
    assert_eq!(sinks[1]["name"], "Made-up channel");
    assert_eq!(sinks[1]["external"], true);
    assert_eq!(sinks[1]["version"], 1);
    assert_eq!(sinks[1]["capability"], "receive-research-alert");
    let (status, rule) = server.rule_on(ID).await;
    assert_eq!(status, StatusCode::OK, "{rule}");
    assert_eq!(rule["sinkId"], ID);
}

#[tokio::test]
async fn a_channel_listed_and_not_granted_or_granted_and_not_listed_is_not_there() {
    let fake = fake();
    let server = server_with(listed_and_granted(&fake, &["email"])).await;
    let path = format!("/v1/projects/{PROJECT}/alert-sinks");
    let (_, sinks) = server.send(Method::GET, &path, None).await;
    assert_eq!(sinks.as_array().map(Vec::len), Some(1), "{sinks}");
    let (status, _) = server.rule_on(ID).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn an_alert_for_a_channel_is_queued_then_delivered_with_its_bytes() {
    let fake = fake();
    let server = granted_server(&fake).await;
    let (queued, job) = server.raised().await;
    assert_eq!(queued.delivery, Delivery::Queued);
    assert_eq!(queued.attempts, 0);
    assert_eq!(job.record, Some(queued.id));
    assert_eq!(job.workspace, Some(acme()));

    server.deliver(&job, 1).await.expect("delivered");
    let delivered = server.only_alert().await;
    assert_eq!(delivered.delivery, Delivery::Delivered);
    assert_eq!(delivered.attempts, 1);
    assert_eq!(delivered.delivered_at, Some(TEST_NOW));
    let received = fake.received();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].id, queued.id);
    let expected = AlertDelivery::of(&event_of(&queued).expect("an event")).expect("written");
    assert_eq!(received[0].bytes, expected.bytes);

    server.deliver(&job, 2).await.expect("nothing left to do");
    assert_eq!(server.only_alert().await, delivered);
}

#[tokio::test]
async fn a_server_that_stopped_after_the_receipt_delivers_again_and_the_channel_keeps_one() {
    let fake = fake();
    let server = granted_server(&fake).await;
    let (queued, job) = server.raised().await;
    let event = event_of(&queued).expect("an event");
    let call = ever_pinler_core::contract::Call::new(
        ever_pinler_core::id::CallId(Uuid::from_u128(0xCA11)),
        TEST_NOW + time::Duration::MINUTE,
    );
    let taken = fake
        .deliver(&call, AlertDelivery::of(&event).expect("written"))
        .await;
    assert_eq!(taken, Ok(Receipt::default()));
    super::write_down(
        &server.host.context(&server.module),
        &job,
        Delivery::Delivering,
        Some(1),
    )
    .await
    .expect("left delivering");

    server.deliver(&job, 2).await.expect("delivered again");
    let alert = server.only_alert().await;
    assert_eq!((alert.delivery, alert.attempts), (Delivery::Delivered, 2));
    assert_eq!(fake.received().len(), 1, "one receipt");
}

#[tokio::test]
async fn a_busy_channel_is_tried_three_times_then_the_alert_fails_and_can_be_tried_again() {
    let fake = fake();
    let server = granted_server(&fake).await;
    let (queued, job) = server.raised().await;
    for attempt in 1..ATTEMPTS {
        fake.answer_next(NextAnswer::Busy);
        let error = server
            .deliver(&job, attempt.unsigned_abs())
            .await
            .expect_err("busy");
        assert!(
            matches!(error, JobError::Retry { wait: None, .. }),
            "{error:?}"
        );
        let alert = server.only_alert().await;
        assert_eq!(
            (alert.delivery, alert.attempts),
            (Delivery::Queued, attempt)
        );
    }
    fake.answer_next(NextAnswer::Silent);
    let ended = server.deliver(&job, ATTEMPTS.unsigned_abs()).await;
    let why = "fake did not take the alert: the made-up channel did not answer";
    assert_eq!(ended, Err(JobError::Permanent(why.to_owned())));
    let alert = server.only_alert().await;
    assert_eq!(
        (alert.delivery, alert.attempts),
        (Delivery::Failed, ATTEMPTS)
    );
    assert_eq!(alert.delivered_at, None);
    assert_eq!(fake.received(), []);

    let path = format!("/v1/projects/{PROJECT}/alerts/{}/retry", queued.id);
    let (status, _) = server.send(Method::POST, &path, None).await;
    assert_eq!(status, StatusCode::OK);
    let alert = server.only_alert().await;
    assert_eq!((alert.delivery, alert.attempts), (Delivery::Queued, 0));
    let jobs = server.host.jobs();
    assert_eq!(jobs.len(), 2, "one more job: {jobs:?}");
    let again = jobs.last().expect("the job of the retry");
    assert_eq!(again.record, Some(queued.id));
    server.deliver(again, 1).await.expect("delivered");
    assert_eq!(server.only_alert().await.delivery, Delivery::Delivered);
    assert_eq!(fake.received().len(), 1);
}

#[tokio::test]
async fn a_refusal_fails_the_alert_at_once() {
    let fake = fake();
    let server = granted_server(&fake).await;
    let (_, job) = server.raised().await;
    fake.answer_next(NextAnswer::Refuse);
    let ended = server.deliver(&job, 1).await;
    let why = "fake did not take the alert: the made-up channel refused the alert";
    assert_eq!(
        ended,
        Err(JobError::Permanent(why.to_owned())),
        "the job says why"
    );
    let alert = server.only_alert().await;
    assert_eq!((alert.delivery, alert.attempts), (Delivery::Failed, 1));
    let log = why.to_owned();
    server.end(&job, JobEnd::Failed { log }).await;
    assert_eq!(server.only_alert().await, alert, "it is written down once");
}

/// A chat service that is asked too often names a time. Coming back at that time is no failed attempt.
#[tokio::test]
async fn a_wait_the_channel_asks_for_uses_up_no_attempt_for_a_day() {
    let fake = fake();
    let server = granted_server(&fake).await;
    let (_, job) = server.raised().await;
    for _ in 0..5 {
        fake.answer_next(NextAnswer::AskedToWait(90));
        let error = server.deliver(&job, 1).await.expect_err("busy");
        let JobError::NotNow { wait, why } = error else {
            panic!("the wait counts, not the attempt: {error:?}");
        };
        assert_eq!(wait, std::time::Duration::from_secs(90));
        assert_eq!(
            why,
            "fake did not take the alert: the made-up channel is busy"
        );
        let alert = server.only_alert().await;
        assert_eq!((alert.delivery, alert.attempts), (Delivery::Queued, 1));
    }

    let a_day_ago = Job {
        queued_at: job.queued_at - time::Duration::DAY,
        ..job.clone()
    };
    fake.answer_next(NextAnswer::AskedToWait(90));
    let error = server.deliver(&a_day_ago, 1).await.expect_err("busy");
    let wait = Some(std::time::Duration::from_secs(90));
    assert!(
        matches!(&error, JobError::Retry { wait: asked, .. } if *asked == wait),
        "after a day the attempts count again: {error:?}"
    );
    fake.answer_next(NextAnswer::AskedToWait(90));
    let last = server.deliver(&a_day_ago, ATTEMPTS.unsigned_abs()).await;
    assert!(matches!(last, Err(JobError::Permanent(_))), "{last:?}");
    assert_eq!(server.only_alert().await.delivery, Delivery::Failed);
}

#[tokio::test]
async fn an_alert_one_recipient_refused_is_partly_delivered_and_not_sent_again() {
    let fake = fake();
    let server = granted_server(&fake).await;
    let (queued, job) = server.raised().await;
    fake.answer_next(NextAnswer::TakenWithout("recipient 2 of PINLER_EXAMPLE_TO"));
    server.deliver(&job, 1).await.expect("taken");
    let alert = server.only_alert().await;
    assert_eq!(alert.delivery, Delivery::PartlyDelivered);
    assert_eq!(alert.delivered_at, Some(TEST_NOW));

    let path = format!("/v1/projects/{PROJECT}/alerts");
    let (_, shown) = server.send(Method::GET, &path, None).await;
    assert!(
        shown
            .to_string()
            .contains(r#""delivery":"partly-delivered""#),
        "{shown}"
    );
    let retry = format!("{path}/{}/retry", queued.id);
    let (status, _) = server.send(Method::POST, &retry, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        server.only_alert().await,
        alert,
        "those who have it get it once"
    );
    assert_eq!(server.host.jobs().len(), 1);
}

#[tokio::test]
async fn a_rule_paused_before_its_attempt_suppresses_the_alert() {
    let fake = fake();
    let server = granted_server(&fake).await;
    let (queued, job) = server.raised().await;
    fake.answer_next(NextAnswer::Busy);
    server.deliver(&job, 1).await.expect_err("busy");
    let state = format!(
        "/v1/projects/{PROJECT}/alert-rules/{}/state",
        queued.rule_id
    );
    let (status, _) = server
        .send(Method::POST, &state, Some(json!({ "enabled": false })))
        .await;
    assert_eq!(status, StatusCode::OK);

    server.deliver(&job, 2).await.expect("written down");
    let alert = server.only_alert().await;
    assert_eq!((alert.delivery, alert.attempts), (Delivery::Suppressed, 1));
    assert_eq!(fake.received(), []);

    let retry = format!("/v1/projects/{PROJECT}/alerts/{}/retry", queued.id);
    let (status, refused) = server.send(Method::POST, &retry, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
}

#[tokio::test]
async fn a_grant_withdrawn_before_the_attempt_suppresses_the_alert() {
    let fake = fake();
    let server = granted_server(&fake).await;
    let (_, job) = server.raised().await;
    let cx = server.host.context(&server.module);
    let other = super::channels::outside(&cx, two_workspaces()[1].id.uuid(), ID).await;
    assert!(
        other.expect("asked").is_none(),
        "the second workspace has no grant"
    );

    let withdrawn = listed_and_granted(&fake, &[])(TestHost::new(server.database.app().await));
    let cx = withdrawn.context(&server.module);
    server.module.jobs()[0]
        .handler
        .run(&cx, &job)
        .await
        .expect("written down");
    let alert = server.only_alert().await;
    assert_eq!((alert.delivery, alert.attempts), (Delivery::Suppressed, 0));
    assert_eq!(fake.received(), []);
}

/// What a listed channel lacks is said at the start, before an alert waits for it.
#[tokio::test]
async fn a_listed_channel_that_cannot_deliver_stops_the_start() {
    let fake = fake();
    let server = granted_server(&fake).await;
    let cx = server.host.context(&server.module);
    let sound = server.module.start_problems(&cx).await;
    assert_eq!(sound, Vec::<String>::new());

    fake.refuse_settings("Set PINLER_EXAMPLE_ADDRESS to send alerts there.");
    let refused = server.module.start_problems(&cx).await;
    assert_eq!(
        refused,
        ["Set PINLER_EXAMPLE_ADDRESS to send alerts there."]
    );

    let listed = [(
        MODULES.to_owned(),
        "@ever-pinler/alert-sink-pager".to_owned(),
    )];
    let env = Env::from_source(HashMap::from(listed)).declared(&variables());
    let host = TestHost::new(server.database.app().await).env(env.expect("both variables"));
    let absent = server
        .module
        .start_problems(&host.context(&server.module))
        .await;
    let sentence =
        "PINLER_ALERT_SINK_MODULES lists the channel pager, which this build does not have.";
    assert_eq!(absent, [sentence]);
    assert_eq!(fake.received(), [], "nothing is sent to find out");
}

#[tokio::test]
async fn a_job_cancelled_while_the_module_was_off_suppresses_the_alert() {
    let fake = fake();
    let server = granted_server(&fake).await;
    let (_, job) = server.raised().await;
    server.end(&job, JobEnd::Cancelled).await;
    assert_eq!(server.only_alert().await.delivery, Delivery::Suppressed);
    server.end(&job, JobEnd::PastLimit).await;
    let kept = server.only_alert().await.delivery;
    assert_eq!(
        kept,
        Delivery::Suppressed,
        "an alert that ended stays as it is"
    );
}

#[tokio::test]
async fn a_job_that_ended_without_its_result_fails_the_alert() {
    let fake = fake();
    let server = granted_server(&fake).await;
    let (_, job) = server.raised().await;
    server.end(&job, JobEnd::PastLimit).await;
    assert_eq!(server.only_alert().await.delivery, Delivery::Failed);
}

#[tokio::test]
async fn the_channel_has_ten_seconds_to_answer() {
    let late = FakeSink::new(Arc::new(FixedClock::at(
        TEST_NOW + time::Duration::seconds(10),
    )));
    let server = granted_server(&late).await;
    let (_, job) = server.raised().await;
    server
        .deliver(&job, 1)
        .await
        .expect_err("the caller stopped waiting");
    assert_eq!(late.received(), []);

    let in_time = FakeSink::new(Arc::new(FixedClock::at(
        TEST_NOW + time::Duration::seconds(9),
    )));
    let server = granted_server(&in_time).await;
    let (_, job) = server.raised().await;
    server.deliver(&job, 1).await.expect("taken in time");
    assert_eq!(in_time.received().len(), 1);
}
