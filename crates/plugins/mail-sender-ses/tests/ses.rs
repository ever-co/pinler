// SPDX-License-Identifier: Apache-2.0
//! The plugin keeps the rules of a mail service over answers in the form of Amazon's public documentation, and says what
//! its own answers mean. No test calls the service. The messages of the topic are signed with a key made for these tests.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops at the first thing that is not as it set it up"
)]

mod support;

use ever_pinler_core::contract::{Failure, Nothing};
use ever_pinler_mail_sender_api::testing::{Bench as _, ServiceAnswer, conformance};
use ever_pinler_mail_sender_api::{
    About, CallbackRead, DomainAsk, DomainName, MailSender, RawValue, RecordFound, RecordKind,
    Report, ReportKind,
};
use ever_pinler_mail_service::testing::{body_of, call, mail};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::outbound::Bytes;
use ever_pinler_plugin_api::plugin::{Plugin as _, Verified, registration_problems};
use ever_pinler_plugin_mail_sender_ses::{Ses, fields};
use ever_pinler_test_utils::TEST_NOW;
use serde_json::{Value, json};
use time::Duration;

use support::{
    CERTIFICATE, SECRET, State, Topical, account_with, event, event_as, there, with_one_mail,
};

#[tokio::test]
async fn it_keeps_the_rules_of_a_mail_service() {
    conformance::sender(&there(State::Open)).await;
}

#[test]
fn the_manifest_is_sound_and_names_every_host() {
    assert_eq!(registration_problems(&Ses), Vec::<String>::new());
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    let manifest = Ses.manifest();
    assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    assert!(!manifest.fake);
    let needed = [fields::REGION, fields::KEY_ID, fields::SECRET];
    let needed = needed.into_iter().collect();
    assert!(manifest.credentials.is_complete(&needed));
    let fields = manifest.credentials.fields.iter();
    let variables = fields.filter(|one| one.variable.is_some());
    assert_eq!(variables.count(), 0, "no account of the operator stands in");
}

#[tokio::test]
async fn a_mail_is_one_signed_call_with_its_whole_bytes() {
    let (played, sent) = with_one_mail().await;
    let asked = played.asked();
    let [call] = asked.as_slice() else {
        panic!("one call, not {}", asked.len());
    };
    let address = "https://email.eu-west-1.amazonaws.com/v2/email/outbound-emails";
    assert_eq!(call.url.as_str(), address);
    let body = body_of(call);
    assert_eq!(body["FromEmailAddress"], "news@example.com");
    assert_eq!(body["ConfigurationSetName"], "reports");
    let tracking = &body["ConfigurationOverrides"]["Tracking"];
    let off = json!({ "ClickTrackingEnabled": "DISABLED", "OpenTrackingEnabled": "DISABLED" });
    assert_eq!(*tracking, off);
    let written = format!("{:?}{}", call.headers, body);
    assert!(!written.contains(SECRET), "the secret never travels");
    let headers = played.arrived()[0].headers.clone();
    let from = headers.iter().find(|(name, _)| name == "From");
    let (_, from) = from.expect("a sender");
    assert!(from.ends_with(" <news@example.com>"), "{from}");
    assert_eq!(from.matches('@').count(), 1, "a name adds no address");
    assert_eq!(sent.message_id.as_str(), "<m-1@eu-west-1.amazonses.com>");
}

#[tokio::test]
async fn an_account_without_a_configuration_set_names_none() {
    let played = there(State::Open);
    let account = account_with(&[(fields::CONFIGURATION_SET, "")]);
    let sent = played.sender_for(&account).send(&call(), mail("k-1")).await;
    sent.expect("a mail it takes");
    let body = body_of(&played.asked()[0]);
    assert_eq!(body.get("ConfigurationSetName"), None);
}

#[tokio::test]
async fn an_error_of_the_server_is_not_known_and_nothing_is_tried_again() {
    let played = there(State::Open);
    assert!(played.next(ServiceAnswer::Code("outcome_unknown", None)));
    let error = played.sender().send(&call(), mail("k-1")).await;
    let error = error.expect_err("an error of the server");
    let read = (&*error.code, error.kind);
    assert_eq!(read, ("outcome_unknown", Failure::Permanent));
    assert_eq!(played.asked().len(), 1);
}

#[tokio::test]
async fn a_refusal_names_what_a_person_can_mend() {
    for (state, code, sentence) in [
        (State::Sandbox, "account_stopped", "still in the sandbox"),
        (
            State::NoSet,
            "login_refused",
            "no configuration set of this name",
        ),
        (
            State::OnlyReads,
            "login_refused",
            "the rights ses:SendEmail",
        ),
    ] {
        let played = there(state);
        let error = played.sender().send(&call(), mail("k-1")).await;
        let error = error.expect_err("a refusal");
        assert_eq!((&*error.code, error.kind), (code, Failure::Halt));
        let person = error.person.expect("a sentence");
        assert!(person.contains(sentence), "{person}");
        assert!(!error.log.contains('@'), "{}", error.log);
    }
}

#[test]
fn a_field_that_cannot_be_used_is_told_without_repeating_it() {
    let played = there(State::Open);
    let configured = |changed: &[(&'static str, &str)]| {
        let account = account_with(changed);
        Ses.configured(&played.handle(&account))
    };
    assert_eq!(configured(&[]), Ok(()));
    assert_eq!(configured(&[(fields::TOPIC, "")]), Ok(()));
    for (field, wrong) in [
        (fields::REGION, "mars-1"),
        (fields::REGION, ""),
        (fields::KEY_ID, "AKID\r\nx: y"),
        (fields::SECRET, ""),
        (fields::TOPIC, "arn:aws:sns:mars-1:1:made-up"),
    ] {
        let error = configured(&[(field, wrong)]).expect_err(field);
        assert_eq!(error.kind, Failure::Halt, "{field}");
        let told = format!("{} {}", error.log, error.person.expect("a sentence"));
        let repeats = !wrong.is_empty() && told.contains(wrong);
        assert!(!repeats, "{field}: {told}");
    }
}

#[tokio::test]
async fn without_a_topic_there_are_no_reports() {
    let played = there(State::Open);
    let sender = played.sender_for(&account_with(&[(fields::TOPIC, "")]));
    let can = sender.describe(&call(), Nothing {}).await;
    let can = can.expect("a description");
    assert_eq!((can.reports.len(), can.callback), (0, None));
    let request = Topical::notice("{}").signed();
    let refused = sender.read_callback(&call(), request).await;
    assert_eq!(refused.expect_err("no proof").code, "callback_refused");
}

fn asks_for_a_yes() -> Topical {
    Topical {
        kind: "SubscriptionConfirmation",
        message: "You have chosen to subscribe.".to_owned(),
        token: Some("made-up-token"),
        ..Topical::notice("")
    }
}

#[tokio::test]
async fn our_topic_gets_its_yes_at_amazon_and_nowhere_else() {
    let played = there(State::Open);
    let asks = asks_for_a_yes().signed();
    let read = played.sender().read_callback(&call(), asks).await;
    let read = read.expect("a proven request");
    assert_eq!((read.reports.len(), read.reply.status), (0, 200));
    let asked = played.asked();
    let addresses: Vec<&str> = asked.iter().map(|one| one.url.as_str()).collect();
    let topic = "arn%3Aaws%3Asns%3Aeu-west-1%3A123456789012%3Areports";
    let yes = format!(
        "https://sns.eu-west-1.amazonaws.com/?Action=ConfirmSubscription&TopicArn={topic}&Token=made-up-token"
    );
    assert_eq!(
        addresses,
        [CERTIFICATE, yes.as_str()],
        "the address in the message leads elsewhere and is not used"
    );
}

#[tokio::test]
async fn a_yes_that_did_not_arrive_is_asked_for_again() {
    let played = there(State::NoYes);
    let asks = asks_for_a_yes().signed();
    let answer = played.sender().read_callback(&call(), asks).await;
    let error = answer.expect_err("no yes");
    assert_eq!((&*error.code, error.kind), ("server_busy", Failure::Retry));
}

#[tokio::test]
async fn a_message_of_another_topic_version_or_host_asks_for_nothing() {
    let other_host = CERTIFICATE.replace("amazonaws.com", "amazonaws.com.evil.test");
    for (step, wrong) in [
        (
            "topic",
            Topical {
                topic: "arn:aws:sns:eu-west-1:210987654321:reports",
                ..asks_for_a_yes()
            },
        ),
        (
            "signature version",
            Topical {
                version: "1",
                ..Topical::notice("{}")
            },
        ),
        (
            "certificate",
            Topical {
                certificate: other_host,
                ..Topical::notice("{}")
            },
        ),
    ] {
        let played = there(State::Open);
        let refused = played.sender().read_callback(&call(), wrong.signed()).await;
        let error = refused.expect_err(step);
        assert_eq!((&*error.code, &*error.log), ("callback_refused", step));
        assert_eq!(played.asked().len(), 0, "{step}: nothing is asked for");
    }
}

/// SNS takes a refusal as the end of a message, so a report that waited over a night still counts.
#[tokio::test]
async fn a_report_counts_for_two_days() {
    let read_after = async |age: Duration| {
        let mut notice = Topical::notice(event("Open", "m-1", None, TEST_NOW).to_string());
        notice.at = TEST_NOW - age;
        let played = there(State::Open);
        let read = played
            .sender()
            .read_callback(&call(), notice.signed())
            .await;
        read.map(|read| read.reply.status)
            .map_err(|error| error.log)
    };
    assert_eq!(read_after(Duration::hours(48)).await, Ok(200));
    let late = read_after(Duration::hours(48) + Duration::SECOND).await;
    assert_eq!(late, Err("time".to_owned()));
}

#[tokio::test]
async fn a_report_without_its_envelope_says_what_to_switch_off() {
    let mut request = Topical::notice("{}").signed();
    request.body = Bytes(
        event("Bounce", "m-1", None, TEST_NOW)
            .to_string()
            .into_bytes(),
    );
    request.headers.push(RawValue {
        name: "x-amz-sns-rawdelivery".to_owned(),
        value: "true".to_owned(),
    });
    let played = there(State::Open);
    let refused = played.sender().read_callback(&call(), request).await;
    let error = refused.expect_err("nothing proves it");
    assert_eq!(
        (&*error.code, &*error.log),
        ("callback_refused", "raw delivery")
    );
    let person = error.person.expect("a sentence");
    assert!(person.contains("raw message delivery"), "{person}");
    assert_eq!(played.asked().len(), 0);
}

#[tokio::test]
async fn a_certificate_that_is_not_there_proves_nothing() {
    let played = there(State::Open);
    let wrong = Topical {
        certificate: CERTIFICATE.replace("0a1b2c", "ffffff"),
        ..Topical::notice("{}")
    };
    let refused = played.sender().read_callback(&call(), wrong.signed()).await;
    let error = refused.expect_err("no certificate");
    assert_eq!(
        (&*error.code, &*error.log),
        ("callback_refused", "certificate")
    );
}

async fn read(sender: &dyn MailSender, message: &Value) -> CallbackRead {
    let request = Topical::notice(message.to_string()).signed();
    let read = sender.read_callback(&call(), request).await;
    read.expect("a proven request")
}

async fn report_of(sender: &dyn MailSender, message: &Value) -> Report {
    let mut read = read(sender, message).await;
    assert_eq!(read.reports.len(), 1, "one report");
    read.reports.remove(0)
}

#[tokio::test]
async fn one_certificate_is_asked_for_once() {
    let played = there(State::Open);
    let sender = played.sender();
    for _ in 0..3 {
        read(
            sender.as_ref(),
            &event("Open", "m-1", Some("k-1"), TEST_NOW),
        )
        .await;
    }
    assert_eq!(played.asked().len(), 1);
}

#[tokio::test]
async fn a_report_names_the_mail_the_reason_and_its_own_id() {
    let (played, sent) = with_one_mail().await;
    let sender = played.sender();
    let mut bounce = event_as(ReportKind::BouncedForGood, "m-1", "k-1", TEST_NOW);
    let report = report_of(sender.as_ref(), &bounce).await;
    assert_eq!(report.id.as_str(), "feedback-1");
    assert_eq!(report.code.as_deref(), Some("5.1.1"));
    assert_eq!(report.at, TEST_NOW);
    // The notice of a domain has another name for its kind, and no tags.
    let notice = bounce.as_object_mut().expect("fields");
    let kind = notice.remove("eventType").expect("a kind");
    notice.insert("notificationType".to_owned(), kind);
    bounce["mail"]["tags"] = Value::Null;
    bounce["bounce"]["bouncedRecipients"] = json!([{ "emailAddress": "somebody" }]);
    let report = report_of(sender.as_ref(), &bounce).await;
    assert_eq!(report.about, About::ServiceId(sent.service_id));
    assert_eq!((report.id.as_str(), report.code), ("feedback-1", None));
}

#[tokio::test]
async fn what_is_no_bounce_and_no_complaint_is_told_for_what_it_is() {
    let played = there(State::Open);
    let sender = played.sender();
    let virus = event("Reject", "m-1", Some("k-1"), TEST_NOW);
    let report = report_of(sender.as_ref(), &virus).await;
    assert_eq!(
        (report.kind, report.is_final),
        (ReportKind::BouncedForNow, true)
    );
    let mut praise = event_as(ReportKind::Complained, "m-1", "k-1", TEST_NOW);
    praise["complaint"]["complaintFeedbackType"] = json!("not-spam");
    assert_eq!(read(sender.as_ref(), &praise).await.reports.len(), 0);
    let sentence = "Successfully validated SNS topic for Amazon SES event publishing.";
    let request = Topical::notice(sentence).signed();
    let connected = sender.read_callback(&call(), request).await;
    let connected = connected.expect("a proven request");
    assert_eq!(connected.reports.len(), 0);
}

#[tokio::test]
async fn a_report_that_cannot_be_used_is_counted() {
    let played = there(State::Open);
    for part in ["bounce", "mail"] {
        let mut event = event_as(ReportKind::BouncedForGood, "m-1", "k-1", TEST_NOW);
        event.as_object_mut().expect("fields").remove(part);
        let read = read(played.sender().as_ref(), &event).await;
        assert_eq!((read.reports.len(), read.left_out), (0, 1), "{part}");
    }
    for (body, left_out) in [
        (event("Bounced Anew", "m-1", Some("k-1"), TEST_NOW), 1),
        (json!({ "bounce": {} }), 1),
        (event("Send", "m-1", Some("k-1"), TEST_NOW), 0),
    ] {
        let read = read(played.sender().as_ref(), &body).await;
        assert_eq!((read.reports.len(), read.left_out), (0, left_out), "{body}");
    }
}

fn ask(name: &str) -> DomainAsk {
    DomainAsk {
        domain: DomainName::parse(name).expect("a domain"),
    }
}

#[tokio::test]
async fn the_records_of_a_domain_are_put_together_from_its_parts() {
    let sender = there(State::Open).sender();
    let state = sender.domain(&call(), ask("news.example.com")).await;
    let state = state.expect("a state");
    let read = |one: &ever_pinler_mail_sender_api::DnsRecord| {
        let found = one.found == RecordFound::Found;
        (one.kind, one.name.clone(), one.value.clone(), found)
    };
    let records: Vec<_> = state.records.iter().map(read).collect();
    let alias = |token: &str| {
        let name = format!("{token}._domainkey.news.example.com");
        let value = format!("{token}.dkim.amazonses.com");
        (RecordKind::Cname, name, value, false)
    };
    let own = |kind, value: &str| {
        let name = "bounce.news.example.com".to_owned();
        (kind, name, value.to_owned(), true)
    };
    let expected = [
        alias("made-up-one"),
        alias("made-up-two"),
        alias("made-up-three"),
        own(RecordKind::Mx, "10 feedback-smtp.eu-west-1.amazonses.com"),
        own(RecordKind::Txt, "v=spf1 include:amazonses.com ~all"),
    ];
    assert_eq!(records, expected);
}

#[tokio::test]
async fn a_domain_with_its_own_key_or_none_names_no_record() {
    let sender = there(State::Open).sender();
    for (name, verified) in [("own.example.com", true), ("elsewhere.test", false)] {
        let state = sender.domain(&call(), ask(name)).await.expect("a state");
        assert_eq!(
            (state.verified, state.records.len()),
            (verified, 0),
            "{name}"
        );
    }
    let sender = there(State::OnlySends).sender();
    let error = sender.domain(&call(), ask("news.example.com")).await;
    let error = error.expect_err("no right to read");
    let read = (&*error.code, error.kind);
    assert_eq!(read, ("key_may_not_read", Failure::Permanent));
}

#[tokio::test]
async fn a_check_says_what_the_account_may_do() {
    let check = async |state| {
        let host = there(state).handle(&account_with(&[]));
        Ses.verify(host).await.expect("an answer")
    };
    for (state, sentence) in [
        (State::Open, "50000 e-mails a day and 14 a second"),
        (State::Sandbox, "still in the sandbox"),
        (State::OnlySends, "shows with the first e-mail"),
    ] {
        let Verified::Works { note: Some(note) } = check(state).await else {
            panic!("it works: {sentence}");
        };
        assert!(note.contains(sentence), "{note}");
        assert!(note.contains("a dead-letter queue"), "{note}");
    }
    let no_topic = there(State::Open).handle(&account_with(&[(fields::TOPIC, "")]));
    let Ok(Verified::Works { note: Some(note) }) = Ses.verify(no_topic).await else {
        panic!("it works without reports");
    };
    assert!(!note.contains("queue"), "{note}");
    let still = check(State::StandsStill).await;
    let Verified::Refused { sentence } = still else {
        panic!("it does not send: {still:?}");
    };
    assert!(sentence.contains("does not let this account send"));
}
