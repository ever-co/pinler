// SPDX-License-Identifier: Apache-2.0
use ever_pinler_core::contract::Failure;
use time::macros::datetime;

use super::*;

const ALERT: Uuid = Uuid::from_u128(0x0195_a000_0000_7000_8000_0000_0000_a001);
const PROJECT: Uuid = Uuid::from_u128(0x0195_a000_0000_7000_8000_0000_0000_b001);
const RUN: Uuid = Uuid::from_u128(0x0195_a000_0000_7000_8000_0000_0000_c001);
const EARLIER: Uuid = Uuid::from_u128(0x0195_a000_0000_7000_8000_0000_0000_c000);

fn event(trigger: &str) -> AlertEvent {
    let measured = trigger == "rank-changed";
    AlertEvent {
        version: VERSION,
        id: ALERT,
        project_id: PROJECT,
        trigger: AlertKind::parse(trigger).expect("a kind"),
        run_id: Some(RUN),
        baseline_run_id: measured.then_some(EARLIER),
        observed_at: datetime!(2026-03-02 09:00:00.25 UTC),
        previous_position: measured.then_some(7),
        current_position: measured.then_some(3),
        details: Vec::new(),
    }
}

fn refused(delivery: &AlertDelivery) -> CallError {
    let error = delivery.check().expect_err("refused");
    assert_eq!(error.kind, Failure::Permanent, "{error:?}");
    assert_eq!(&*error.code, codes::MALFORMED, "{error:?}");
    assert_eq!(error.person.as_deref(), Some(failure::MALFORMED));
    error
}

/// The bytes of each of the eight kinds of the first release, as its sender wrote them.
const GOLDEN: [(&str, &str); 8] = [
    (
        "run-failed",
        r#"{"version":1,"id":"0195a000-0000-7000-8000-00000000a001","projectId":"0195a000-0000-7000-8000-00000000b001","trigger":"run-failed","runId":"0195a000-0000-7000-8000-00000000c001","baselineRunId":null,"observedAt":"2026-03-02T09:00:00.250Z","previousPosition":null,"currentPosition":null}"#,
    ),
    (
        "rank-changed",
        r#"{"version":1,"id":"0195a000-0000-7000-8000-00000000a001","projectId":"0195a000-0000-7000-8000-00000000b001","trigger":"rank-changed","runId":"0195a000-0000-7000-8000-00000000c001","baselineRunId":"0195a000-0000-7000-8000-00000000c000","observedAt":"2026-03-02T09:00:00.250Z","previousPosition":7,"currentPosition":3}"#,
    ),
    (
        "listing-removed",
        r#"{"version":1,"id":"0195a000-0000-7000-8000-00000000a001","projectId":"0195a000-0000-7000-8000-00000000b001","trigger":"listing-removed","runId":"0195a000-0000-7000-8000-00000000c001","baselineRunId":null,"observedAt":"2026-03-02T09:00:00.250Z","previousPosition":null,"currentPosition":null}"#,
    ),
    (
        "outreach-needs-you",
        r#"{"version":1,"id":"0195a000-0000-7000-8000-00000000a001","projectId":"0195a000-0000-7000-8000-00000000b001","trigger":"outreach-needs-you","runId":"0195a000-0000-7000-8000-00000000c001","baselineRunId":null,"observedAt":"2026-03-02T09:00:00.250Z","previousPosition":null,"currentPosition":null}"#,
    ),
    (
        "pitch-drafted",
        r#"{"version":1,"id":"0195a000-0000-7000-8000-00000000a001","projectId":"0195a000-0000-7000-8000-00000000b001","trigger":"pitch-drafted","runId":"0195a000-0000-7000-8000-00000000c001","baselineRunId":null,"observedAt":"2026-03-02T09:00:00.250Z","previousPosition":null,"currentPosition":null}"#,
    ),
    (
        "mention-live",
        r#"{"version":1,"id":"0195a000-0000-7000-8000-00000000a001","projectId":"0195a000-0000-7000-8000-00000000b001","trigger":"mention-live","runId":"0195a000-0000-7000-8000-00000000c001","baselineRunId":null,"observedAt":"2026-03-02T09:00:00.250Z","previousPosition":null,"currentPosition":null}"#,
    ),
    (
        "mention-removed",
        r#"{"version":1,"id":"0195a000-0000-7000-8000-00000000a001","projectId":"0195a000-0000-7000-8000-00000000b001","trigger":"mention-removed","runId":"0195a000-0000-7000-8000-00000000c001","baselineRunId":null,"observedAt":"2026-03-02T09:00:00.250Z","previousPosition":null,"currentPosition":null}"#,
    ),
    (
        "submissions-weekly",
        r#"{"version":1,"id":"0195a000-0000-7000-8000-00000000a001","projectId":"0195a000-0000-7000-8000-00000000b001","trigger":"submissions-weekly","runId":"0195a000-0000-7000-8000-00000000c001","baselineRunId":null,"observedAt":"2026-03-02T09:00:00.250Z","previousPosition":null,"currentPosition":null}"#,
    ),
];

#[test]
fn each_kind_of_the_first_release_is_written_byte_for_byte() {
    for (trigger, golden) in GOLDEN {
        let delivery = AlertDelivery::of(&event(trigger)).expect("written");
        assert_eq!(delivery.bytes, golden, "{trigger}");
        assert_eq!(delivery.check(), Ok(()), "{trigger}");
        let read: AlertEvent = serde_json::from_str(golden).expect("read");
        assert_eq!(read, event(trigger), "{trigger}");
    }
}

#[test]
fn an_alert_without_a_run_writes_null_and_a_later_kind_goes_through() {
    let mut later = event("clicks-fell");
    later.run_id = None;
    let delivery = AlertDelivery::of(&later).expect("written");
    assert!(
        delivery
            .bytes
            .contains(r#""trigger":"clicks-fell","runId":null,"#),
        "{}",
        delivery.bytes
    );
    assert_eq!(delivery.check(), Ok(()));
}

/// The clock of a server and its database count finer than the bytes.
#[test]
fn a_time_between_two_milliseconds_is_delivered_as_the_bytes_say_it() {
    let mut finer = event("run-failed");
    finer.observed_at = datetime!(2026-03-02 09:00:00.250_617_9 UTC);
    let delivery = AlertDelivery::of(&finer).expect("written");
    assert_eq!(delivery.check(), Ok(()));
    assert_eq!(delivery.event, event("run-failed"));
    assert_eq!(delivery.bytes, GOLDEN[0].1);
}

#[test]
fn bytes_that_say_something_else_are_refused() {
    let mut delivery = AlertDelivery::of(&event("run-failed")).expect("written");
    delivery.bytes = delivery.bytes.replace("run-failed", "listing-removed");
    let error = refused(&delivery);
    assert_eq!(error.log, "the bytes and the event disagree");
}

#[test]
fn bytes_in_another_order_or_not_json_are_refused() {
    let mut delivery = AlertDelivery::of(&event("run-failed")).expect("written");
    delivery.bytes = delivery.bytes.replace(
        r#"{"version":1,"id":"0195a000-0000-7000-8000-00000000a001","#,
        r#"{"id":"0195a000-0000-7000-8000-00000000a001","version":1,"#,
    );
    assert_eq!(
        refused(&delivery).log,
        "the bytes are not written in the order of the event"
    );
    delivery.bytes = "not json".to_owned();
    assert_eq!(refused(&delivery).log, "the bytes are not an alert event");
    let mut extra = AlertDelivery::of(&event("run-failed")).expect("written");
    extra.bytes = extra
        .bytes
        .replace(r#""version":1,"#, r#""version":1,"workspaceId":"acme","#);
    assert_eq!(refused(&extra).log, "the bytes are not an alert event");
}

#[test]
fn an_event_no_channel_can_read_is_refused() {
    let mut second = event("run-failed");
    second.version = 2;
    assert_eq!(
        refused(&AlertDelivery::of(&second).expect("written")).log,
        "the version is not 1"
    );
    let mut half = event("run-failed");
    half.current_position = Some(4);
    let half = AlertDelivery::of(&half).expect("written");
    assert_eq!(refused(&half).log, "a position is missing or below 1");
    let mut zero = event("rank-changed");
    zero.previous_position = Some(0);
    assert_eq!(
        refused(&AlertDelivery::of(&zero).expect("written")).log,
        "a position is missing or below 1"
    );
    let mut unmeasured = event("rank-changed");
    unmeasured.previous_position = None;
    unmeasured.current_position = None;
    let unmeasured = AlertDelivery::of(&unmeasured).expect("written");
    assert_eq!(refused(&unmeasured).log, "a move of rank has no positions");
}

#[test]
fn a_channel_is_a_word_other_than_inbox_with_a_name() {
    let ready = |id: &str, name: &str| SinkAbout {
        id: id.to_owned(),
        name: name.to_owned(),
    };
    assert_eq!(ready("email", "Email").problem(), None);
    assert_eq!(ready("local-file", "File").problem(), None);
    for id in ["", "Email", "1mail", "e mail", "inbox", &"a".repeat(65)] {
        assert!(ready(id, "Email").problem().is_some(), "{id}");
    }
    assert_eq!(ready("email", " ").problem(), Some("a channel has a name"));
}

#[test]
fn an_alert_that_says_more_has_a_tenth_key_at_the_end() {
    let mut weekly = event("visibility-weekly");
    weekly.details = vec!["Visibility: 42%.".to_owned()];
    let delivery = AlertDelivery::of(&weekly).expect("written");
    let end = r#""currentPosition":null,"details":["Visibility: 42%."]}"#;
    assert!(delivery.bytes.ends_with(end), "{}", delivery.bytes);
    delivery.check().expect("a channel takes it");
}
