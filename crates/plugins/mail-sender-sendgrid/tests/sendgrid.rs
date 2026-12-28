// SPDX-License-Identifier: Apache-2.0
//! The plugin keeps the rules of a mail service over answers in the form of SendGrid's public documentation, and says what
//! its own answers mean. No test calls the service.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops at the first thing that is not as it set it up"
)]

mod support;

use std::collections::HashSet;

use ever_pinler_core::contract::{Failure, Nothing};
use ever_pinler_mail_api::Header;
use ever_pinler_mail_sender_api::testing::{Bench as _, ServiceAnswer, conformance};
use ever_pinler_mail_sender_api::{
    About, CallbackRead, DnsRecord, DomainAsk, DomainName, DomainState, RecordFound, RecordKind,
    Report, ReportKind,
};
use ever_pinler_mail_service::testing::{Played, body_of, call, mail};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::plugin::{Plugin as _, Verified, registration_problems};
use ever_pinler_plugin_mail_sender_sendgrid::{EU_HOST, SendGrid, fields};
use ever_pinler_test_utils::TEST_NOW;
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};

use support::{KEY, Key, SendGridThere, event_of, there, with_one_mail};

#[tokio::test]
async fn it_keeps_the_rules_of_a_mail_service() {
    conformance::sender(&there(Key::Everything)).await;
}

#[test]
fn the_manifest_is_sound_and_matches_what_is_registered() {
    assert_eq!(registration_problems(&SendGrid), Vec::<String>::new());
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    let manifest = SendGrid.manifest();
    assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    assert!(!manifest.fake);
    let key = [fields::API_KEY].into_iter().collect();
    assert!(manifest.credentials.is_complete(&key));
    let fields = manifest.credentials.fields.iter();
    let variables = fields.filter(|one| one.variable.is_some());
    assert_eq!(variables.count(), 0, "no account of the operator stands in");
}

#[tokio::test]
async fn a_mail_is_one_call_and_nothing_is_added_to_it() {
    let (played, sent) = with_one_mail().await;
    assert_eq!(sent.service_id.as_str(), "m-1");
    assert_eq!(sent.message_id, mail("k-1").message_id);
    let asked = played.asked();
    let addresses: Vec<&str> = asked.iter().map(|one| one.url.as_str()).collect();
    assert_eq!(addresses, ["https://api.sendgrid.com/v3/mail/send"]);
    let body = body_of(&asked[0]);
    let from = json!({ "name": "Ada, \"the\" editor", "email": "news@example.com" });
    assert_eq!(body["from"], from);
    assert_eq!(body["reply_to"], json!({ "email": "ada@example.com" }));
    let kinds: Vec<&Value> = body["content"].as_array().expect("parts").iter().collect();
    assert_eq!(kinds.len(), 1, "no part for a page that is not there");
    assert_eq!(body["mail_settings"]["footer"]["enable"], false);
    let tracking = body["tracking_settings"].as_object().expect("the settings");
    let mut names: Vec<&str> = tracking.keys().map(String::as_str).collect();
    names.sort_unstable();
    let all = [
        "click_tracking",
        "ganalytics",
        "open_tracking",
        "subscription_tracking",
    ];
    assert_eq!(names, all);
    assert!(tracking.values().all(|one| one["enable"] == false));
    assert_eq!(tracking["click_tracking"]["enable_text"], false);
}

#[tokio::test]
async fn an_account_in_the_european_union_has_its_own_host() {
    let played = there(Key::Everything);
    let account = [
        (fields::API_KEY, KEY.to_owned()),
        (fields::REGION, "EU".to_owned()),
    ];
    let sent = played.sender_for(&account).send(&call(), mail("k-1")).await;
    sent.expect("a mail it takes");
    assert_eq!(played.asked()[0].url.host_str(), Some(EU_HOST));
}

#[tokio::test]
async fn two_headers_with_one_name_never_leave() {
    let played = there(Key::Everything);
    let mut twice = mail("k-1");
    let header = |name, value| Header::new(name, value).expect("a header");
    twice.headers = vec![header("X-Part", "1"), header("x-part", "2")];
    let error = played.sender().send(&call(), twice).await;
    assert_eq!(error.expect_err("a refusal").code, "message_refused");
    assert_eq!(played.asked().len(), 0);
}

#[tokio::test]
async fn an_error_of_the_server_is_not_known_and_nothing_is_tried_again() {
    let played = there(Key::Everything);
    assert!(played.next(ServiceAnswer::Code("outcome_unknown", None)));
    let error = played.sender().send(&call(), mail("k-1")).await;
    let error = error.expect_err("an error of the server");
    let read = (&*error.code, error.kind);
    assert_eq!(read, ("outcome_unknown", Failure::Permanent));
    assert_eq!(played.asked().len(), 1);
}

#[tokio::test]
async fn a_key_without_the_right_to_send_is_told_what_is_missing() {
    let error = there(Key::OnlyReads)
        .sender()
        .send(&call(), mail("k-1"))
        .await;
    let error = error.expect_err("no right");
    assert_eq!((&*error.code, error.kind), ("login_refused", Failure::Halt));
    let person = error.person.expect("a sentence");
    assert!(person.contains("access to Mail Send"), "{person}");
}

#[test]
fn a_field_that_cannot_be_used_is_told_without_repeating_it() {
    let played = there(Key::Everything);
    let good = SendGridThere::new(Key::Everything).shown_key();
    let configured = |region: &str, key: &str| {
        let account = [
            (fields::API_KEY, KEY.to_owned()),
            (fields::REGION, region.to_owned()),
            (fields::VERIFICATION_KEY, key.to_owned()),
        ];
        SendGrid.configured(&played.handle(&account))
    };
    for (region, key) in [("", ""), ("eu", ""), ("global", &*good)] {
        assert_eq!(configured(region, key), Ok(()), "{region}");
    }
    for (region, key) in [("mars", ""), ("", "made-up"), ("", "bWFkZS11cA==")] {
        let error = configured(region, key).expect_err("no account");
        assert_eq!(error.kind, Failure::Halt);
        let told = format!("{} {}", error.log, error.person.expect("a sentence"));
        for typed in [region, key] {
            assert!(typed.is_empty() || !told.contains(typed), "{told}");
        }
    }
}

#[tokio::test]
async fn without_a_verification_key_there_are_no_reports() {
    let service = SendGridThere::new(Key::Everything);
    let request = service.tells(&json!([]), TEST_NOW);
    let account = [(fields::API_KEY, KEY.to_owned())];
    let sender = there(Key::Everything).sender_for(&account);
    let can = sender.describe(&call(), Nothing {}).await;
    let can = can.expect("a description");
    assert_eq!((can.reports.len(), can.callback), (0, None));
    let refused = sender.read_callback(&call(), request).await;
    assert_eq!(refused.expect_err("no proof").code, "callback_refused");
}

/// What the plugin reads in a list that was signed at this time. An error is the step that refused it.
async fn read_at(events: &Value, told_at: OffsetDateTime) -> Result<CallbackRead, String> {
    let service = SendGridThere::new(Key::Everything);
    let request = service.tells(events, told_at);
    let played = Played::new(service);
    let read = played.sender().read_callback(&call(), request).await;
    read.map_err(|error| error.log)
}

async fn read(events: &Value) -> CallbackRead {
    read_at(events, TEST_NOW).await.expect("a proven request")
}

#[tokio::test]
async fn five_hundred_reports_in_one_request_count_once_each() {
    let event = |number: usize| {
        let id = format!("m-{number}");
        let key = format!("k-{number}");
        event_of("delivered", &id, Some(&key), TEST_NOW)
    };
    let mut events: Vec<Value> = (0..497).map(event).collect();
    events.extend([event(3), event(3), event(250)]);
    assert_eq!(events.len(), 500);
    let reports = read(&json!(events)).await.reports;
    let ids: HashSet<&str> = reports.iter().map(|one| one.id.as_str()).collect();
    assert_eq!((reports.len(), ids.len()), (497, 497));
    let has_our_key = |one: &&Report| matches!(one.about, About::Key(_));
    assert_eq!(reports.iter().filter(has_our_key).count(), 497);
}

#[tokio::test]
async fn one_report_that_cannot_be_used_is_counted_and_does_not_stop_the_others() {
    let good = event_of("delivered", "m-1", Some("k-1"), TEST_NOW);
    let without = |field: &str| {
        let mut event = event_of("spamreport", "m-2", None, TEST_NOW);
        event.as_object_mut().expect("fields").remove(field);
        event
    };
    let mut odd = event_of("delivered", "m-3", Some("k-3"), TEST_NOW);
    odd["timestamp"] = json!([1]);
    let events = [
        without("sg_event_id"),
        without("sg_message_id"),
        without("timestamp"),
        odd,
        event_of("bounced_in_a_new_way", "m-4", Some("k-4"), TEST_NOW),
        json!({ "event": "account_status_change", "type": "compliance_suspend" }),
        event_of("processed", "m-5", Some("k-5"), TEST_NOW),
        good,
    ];
    let read = read(&json!(events)).await;
    let ids: Vec<&str> = read.reports.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(ids, ["delivered-m-1"]);
    assert_eq!(read.left_out, 5);
}

#[tokio::test]
async fn a_mail_from_elsewhere_is_named_by_its_id() {
    let (_, sent) = with_one_mail().await;
    let mut event = event_of("deferred", "m-1", None, TEST_NOW);
    event["timestamp"] = json!(TEST_NOW.unix_timestamp().to_string());
    let reports = read(&json!([event])).await.reports;
    assert_eq!(reports[0].about, About::ServiceId(sent.service_id));
    assert_eq!(reports[0].at, TEST_NOW, "a time that is written as a text");
}

#[tokio::test]
async fn only_what_is_said_of_the_address_is_one_for_good() {
    use ReportKind::{BouncedForGood, BouncedForNow, Unsubscribed};
    for (event, name, value, kind) in [
        ("bounce", "type", "bounce", BouncedForGood),
        ("bounce", "type", "blocked", BouncedForNow),
        ("bounce", "type", "", BouncedForNow),
        ("dropped", "reason", "Bounced Address", BouncedForGood),
        (
            "dropped",
            "reason",
            "Spam Reporting Address",
            BouncedForGood,
        ),
        ("dropped", "reason", "Invalid", BouncedForGood),
        ("dropped", "reason", "Unsubscribed Address", Unsubscribed),
        ("dropped", "reason", "Domain is not allowed", BouncedForNow),
        ("dropped", "reason", "Expired", BouncedForNow),
        ("group_unsubscribe", "reason", "", Unsubscribed),
    ] {
        let mut told = event_of(event, "m-1", Some("k-1"), TEST_NOW);
        told[name] = json!(value);
        told["status"] = json!("5.0.0");
        let reports = read(&json!([told])).await.reports;
        assert_eq!(reports[0].kind, kind, "{event} {value}");
        let is_bounce = kind != Unsubscribed;
        assert_eq!(reports[0].code.is_some(), is_bounce, "{event} {value}");
        assert!(reports[0].is_final);
    }
}

#[tokio::test]
async fn a_request_counts_for_a_day_of_repeats() {
    let events = json!([event_of("delivered", "m-1", Some("k-1"), TEST_NOW)]);
    let day = Duration::hours(25);
    assert!(read_at(&events, TEST_NOW - day).await.is_ok());
    let late = read_at(&events, TEST_NOW - day - Duration::SECOND).await;
    assert_eq!(late.err().as_deref(), Some("time"));
}

async fn domain_of(key: Key, name: &str) -> Result<DomainState, String> {
    let ask = DomainAsk {
        domain: DomainName::parse(name).expect("a domain"),
    };
    let state = there(key).sender().domain(&call(), ask).await;
    state.map_err(|error| error.code.into_owned())
}

#[tokio::test]
async fn the_verified_one_of_two_entries_counts_with_its_records() {
    let state = domain_of(Key::Everything, "news.example.com").await;
    let state = state.expect("a state");
    assert!(state.verified);
    let read = |one: &DnsRecord| (one.name.clone(), one.found.clone());
    let records: Vec<_> = state.records.iter().map(read).collect();
    let expected = [
        ("s1._domainkey.news.example.com", RecordFound::Found),
        ("s2._domainkey.news.example.com", RecordFound::Missing),
        ("em2.news.example.com", RecordFound::Found),
    ];
    assert_eq!(
        records,
        expected.map(|(name, found)| (name.to_owned(), found))
    );
}

#[tokio::test]
async fn every_kind_of_record_is_shown_as_it_is_typed_in() {
    let state = domain_of(Key::Everything, "old.news.example.com").await;
    let state = state.expect("a state");
    assert!(!state.verified);
    let read = |one: &DnsRecord| (one.kind, one.value.clone());
    let records: Vec<_> = state.records.iter().map(read).collect();
    let expected = [
        (RecordKind::Txt, "k=rsa; t=s; p=TUFERVVQ"),
        (RecordKind::Mx, "10 mx.example.net"),
        (RecordKind::Txt, "v=spf1 include:example.net ~all"),
    ];
    assert_eq!(
        records,
        expected.map(|(kind, value)| (kind, value.to_owned()))
    );
    let unknown = domain_of(Key::Everything, "elsewhere.test").await;
    let unknown = unknown.expect("a state");
    assert_eq!((unknown.verified, unknown.records.len()), (false, 0));
    let refused = domain_of(Key::OnlySends, "news.example.com").await;
    assert_eq!(refused.err().as_deref(), Some("key_may_not_read"));
}

#[tokio::test]
async fn a_check_says_what_the_key_may_do() {
    let check = async |key| {
        let account = [(fields::API_KEY, KEY.to_owned())];
        let host = there(key).handle(&account);
        SendGrid.verify(host).await.expect("an answer")
    };
    for (key, sentence) in [
        (Key::Everything, "SendGrid sends for news.example.com."),
        (Key::OnlySends, "read access to the sender authentication"),
        (Key::NoDomains, "No domain is authenticated"),
    ] {
        let Verified::Works { note: Some(note) } = check(key).await else {
            panic!("it works: {sentence}");
        };
        assert!(note.contains(sentence), "{note}");
    }
    for key in [Key::OnlyReads, Key::LetInNowhere] {
        let refused = check(key).await;
        let Verified::Refused { sentence } = refused else {
            panic!("it does not send: {refused:?}");
        };
        assert!(sentence.contains("may not send"), "{sentence}");
    }
}
