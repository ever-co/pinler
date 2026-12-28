// SPDX-License-Identifier: Apache-2.0
//! The suite every channel of [`AlertSink`] passes.
//!
//! A channel's test builds a [`Bench`]: the channel on the clock of [`TEST_NOW`], and a made-up other end that answers
//! what the test asks. [`sink`] runs every promise below on it. Every call is for the installation, as the module of
//! alerts makes it: a channel never learns a workspace.

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Call, CallError, Contract, Failure, Nothing};
use ever_pinler_core::id::CallId;
use ever_pinler_core::name::AlertKind;
use ever_pinler_test_utils::{CountedIds, TEST_NOW};
use time::Duration;
use uuid::Uuid;

use crate::failure::{self, codes};
use crate::{AlertDelivery, AlertEvent, AlertSink, Receipt, VERSION};

/// What the made-up other end does with the next alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtherEnd {
    /// It is busy and asks for a later try.
    Busy,
    /// It refuses the alert, and will refuse it again.
    Refuse,
    /// It takes the alert and its answer never comes.
    Silent,
}

/// What reached the other end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrived {
    /// What the other end tells one alert from another by, such as the id of a message. Two arrivals with the same key
    /// are one receipt.
    pub key: String,
    /// What a person or a program there reads.
    pub text: String,
}

/// What a suite needs of the channel it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The channel under test, on the clock of [`TEST_NOW`].
    fn sink(&self) -> Arc<dyn AlertSink>;

    /// What the other end does with the next alert. After it the other end takes alerts again.
    fn answer_next(&self, answer: OtherEnd);

    /// Everything that reached the other end since the bench was made, in their order.
    async fn arrived(&self) -> Vec<Arrived>;
}

/// The eight kinds of the first release, two kinds of this build that have no run, and one a channel never heard of.
pub const KINDS: [&str; 11] = [
    "run-failed",
    "rank-changed",
    "listing-removed",
    "outreach-needs-you",
    "pitch-drafted",
    "mention-live",
    "mention-removed",
    "submissions-weekly",
    "clicks-fell",
    "page-left-index",
    "a-later-kind",
];

const PROJECT: Uuid = Uuid::from_u128(0x0195_a000_0000_7000_8000_0000_0000_b001);
const RUN: Uuid = Uuid::from_u128(0x0195_a000_0000_7000_8000_0000_0000_c001);
const EARLIER: Uuid = Uuid::from_u128(0x0195_a000_0000_7000_8000_0000_0000_c000);

/// A call for the installation, as the module of alerts makes it. The caller waits for a minute.
fn call() -> Call {
    Call::new(CallId(CountedIds::nth(0xA1E7)), TEST_NOW + Duration::MINUTE)
}

/// Alert number `count`, of this kind. A kind of this build has no run; a move of rank has its two positions.
#[must_use]
pub fn event(count: u16, trigger: &str) -> AlertEvent {
    let measured = trigger == "rank-changed";
    let has_run = !matches!(trigger, "clicks-fell" | "page-left-index");
    AlertEvent {
        version: VERSION,
        id: Uuid::from_u128(0x0195_a000_0000_7000_8000_0000_0000_a000 + u128::from(count)),
        project_id: PROJECT,
        trigger: AlertKind::parse(trigger).expect("a kind"),
        run_id: has_run.then_some(RUN),
        baseline_run_id: measured.then_some(EARLIER),
        observed_at: TEST_NOW - Duration::minutes(5),
        previous_position: measured.then_some(7),
        current_position: measured.then_some(3),
        details: Vec::new(),
    }
}

fn delivery(count: u16, trigger: &str) -> AlertDelivery {
    AlertDelivery::of(&event(count, trigger)).expect("written")
}

fn is_failure(error: &CallError, kind: Failure, code: Option<&str>) {
    assert_eq!(error.kind, kind, "{error:?}");
    if let Some(code) = code {
        assert_eq!(&*error.code, code, "{error:?}");
    }
}

/// The arrivals since `before`.
async fn since(bench: &impl Bench, before: usize) -> Vec<Arrived> {
    let arrived = bench.arrived().await;
    let since = arrived.get(before..);
    since.map_or_else(Vec::new, <[Arrived]>::to_vec)
}

async fn count(bench: &impl Bench) -> usize {
    bench.arrived().await.len()
}

/// Everything below, one after the other, on one bench.
pub async fn sink(bench: &impl Bench) {
    about_and_settings(bench).await;
    every_kind_arrives(bench).await;
    a_repeat_is_one_receipt(bench).await;
    busy_is_tried_later(bench).await;
    a_refusal_is_final(bench).await;
    silence_is_tried_later(bench).await;
    malformed_goes_nowhere(bench).await;
    deadline_passed(bench).await;
    through_json(bench).await;
}

/// The channel has an id that is no inbox and a name, and its settings on the bench hold.
pub async fn about_and_settings(bench: &impl Bench) {
    let about = bench.sink().about(&call(), Nothing {}).await;
    let about = about.expect("an id and a name");
    assert_eq!(about.problem(), None, "{about:?}");
    let settings = bench.sink().check_settings(&call(), Nothing {}).await;
    assert_eq!(settings, Ok(Nothing {}));
}

/// Each kind reaches the other end once, each alert under its own key, and a kind the channel never heard of too.
pub async fn every_kind_arrives(bench: &impl Bench) {
    let before = count(bench).await;
    for (count, trigger) in (1..).zip(KINDS) {
        let answer = bench
            .sink()
            .deliver(&call(), delivery(count, trigger))
            .await;
        assert_eq!(answer, Ok(Receipt::default()), "{trigger}");
    }
    let arrived = since(bench, before).await;
    assert_eq!(arrived.len(), KINDS.len(), "one alert, one arrival");
    let keys = arrived.iter().map(|one| &one.key).collect::<BTreeSet<_>>();
    assert_eq!(keys.len(), KINDS.len(), "each alert has its own key");
    assert!(arrived.iter().all(|one| !one.text.trim().is_empty()));
}

/// The same alert twice is one receipt at the other end.
pub async fn a_repeat_is_one_receipt(bench: &impl Bench) {
    let before = count(bench).await;
    for _ in 0..2 {
        let answer = bench
            .sink()
            .deliver(&call(), delivery(50, "run-failed"))
            .await;
        assert_eq!(answer, Ok(Receipt::default()));
    }
    let arrived = since(bench, before).await;
    let keys = arrived.iter().map(|one| &one.key).collect::<BTreeSet<_>>();
    assert_eq!(keys.len(), 1, "{arrived:?}");
}

/// A busy other end is worth another try, which then goes through.
pub async fn busy_is_tried_later(bench: &impl Bench) {
    bench.answer_next(OtherEnd::Busy);
    let error = bench
        .sink()
        .deliver(&call(), delivery(60, "listing-removed"))
        .await;
    is_failure(&error.expect_err("busy"), Failure::Retry, None);
    let again = bench
        .sink()
        .deliver(&call(), delivery(60, "listing-removed"))
        .await;
    assert_eq!(again, Ok(Receipt::default()));
}

/// An alert the other end refuses is never tried again.
pub async fn a_refusal_is_final(bench: &impl Bench) {
    bench.answer_next(OtherEnd::Refuse);
    let error = bench
        .sink()
        .deliver(&call(), delivery(70, "listing-removed"))
        .await;
    is_failure(&error.expect_err("refused"), Failure::Permanent, None);
}

/// No answer in time is worth another try.
pub async fn silence_is_tried_later(bench: &impl Bench) {
    bench.answer_next(OtherEnd::Silent);
    let error = bench
        .sink()
        .deliver(&call(), delivery(80, "run-failed"))
        .await;
    is_failure(&error.expect_err("no answer"), Failure::Retry, None);
}

/// Bytes that say something else than the event go nowhere, with the sentence a person read before.
pub async fn malformed_goes_nowhere(bench: &impl Bench) {
    let before = count(bench).await;
    let mut changed = delivery(90, "run-failed");
    changed.bytes = changed.bytes.replace("run-failed", "listing-removed");
    let error = bench.sink().deliver(&call(), changed).await;
    let error = error.expect_err("malformed");
    is_failure(&error, Failure::Permanent, Some(codes::MALFORMED));
    assert_eq!(error.person.as_deref(), Some(failure::MALFORMED));
    assert_eq!(count(bench).await, before, "nothing went out");
}

/// A caller that stopped waiting gets nothing sent.
pub async fn deadline_passed(bench: &impl Bench) {
    let before = count(bench).await;
    let late = Call::new(CallId(CountedIds::nth(0xA1E8)), TEST_NOW);
    let error = bench
        .sink()
        .deliver(&late, delivery(100, "run-failed"))
        .await;
    is_failure(
        &error.expect_err("too late"),
        Failure::Retry,
        Some(codes::DEADLINE_PASSED),
    );
    assert_eq!(count(bench).await, before, "nothing went out");
}

/// The channel works the same in its JSON form, as a channel of another process would.
pub async fn through_json(bench: &impl Bench) {
    let endpoint = <dyn AlertSink as Contract>::endpoint(bench.sink());
    let remote = <dyn AlertSink as Contract>::remote(endpoint);
    let about = remote.about(&call(), Nothing {}).await;
    assert_eq!(about.expect("an id and a name").problem(), None);
    assert_eq!(
        remote.check_settings(&call(), Nothing {}).await,
        Ok(Nothing {})
    );
    let before = count(bench).await;
    let answer = remote.deliver(&call(), delivery(110, "mention-live")).await;
    assert_eq!(answer, Ok(Receipt::default()));
    assert_eq!(since(bench, before).await.len(), 1);
}
