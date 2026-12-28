// SPDX-License-Identifier: Apache-2.0
//! The plugin keeps the rules of a mail service over answers in the form of Mailgun's public documentation, and says what
//! its own answers mean. No test calls the service.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops at the first thing that is not as it set it up"
)]

mod support;

use ever_pinler_core::contract::{Failure, Nothing};
use ever_pinler_mail_api::{Address, Header};
use ever_pinler_mail_sender_api::testing::{Bench as _, ServiceAnswer, conformance};
use ever_pinler_mail_sender_api::{
    About, CallbackRead, DnsRecord, DomainAsk, DomainName, DomainState, RecordFound, ReportKind,
};
use ever_pinler_mail_service::testing::{Played, call, mail};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::outbound::{HttpRequest, Method};
use ever_pinler_plugin_api::plugin::{Plugin as _, Verified, registration_problems};
use ever_pinler_plugin_mail_sender_mailgun::{EU_HOST, Mailgun, fields};
use ever_pinler_test_utils::TEST_NOW;
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};

use support::{
    Account, DOMAIN, KEY, SIGNING_KEY, event_as, event_of, failed, form_of, signed, there,
    with_one_mail,
};

const ACTIVE: Account = Account::With("active");
const WAITING: Account = Account::With("unverified");

#[tokio::test]
async fn it_keeps_the_rules_of_a_mail_service() {
    conformance::sender(&there(WAITING)).await;
}

#[test]
fn the_manifest_is_sound_and_matches_what_is_registered() {
    assert_eq!(registration_problems(&Mailgun), Vec::<String>::new());
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    let manifest = Mailgun.manifest();
    assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    assert!(!manifest.fake);
    let needed = [fields::API_KEY, fields::DOMAIN].into_iter().collect();
    assert!(manifest.credentials.is_complete(&needed));
    let fields = manifest.credentials.fields.iter();
    let variables = fields.filter(|one| one.variable.is_some());
    assert_eq!(variables.count(), 0, "no account of the operator stands in");
}

#[tokio::test]
async fn a_mail_is_one_call_and_nothing_is_added_to_it() {
    let (played, sent) = with_one_mail().await;
    assert_eq!(sent.service_id.as_str(), "m-1@news.example.com");
    assert_eq!(sent.message_id, mail("k-1").message_id);
    let asked = played.asked();
    let addresses: Vec<&str> = asked.iter().map(|one| one.url.as_str()).collect();
    let expected = "https://api.mailgun.net/v3/news.example.com/messages";
    assert_eq!(addresses, [expected]);
    let form = form_of(&asked[0]);
    let value = |name: &str| form.get(name).map(String::as_str);
    let from = "\"Ada, \\\"the\\\" editor\" <news@example.com>";
    assert_eq!(value("from"), Some(from));
    assert_eq!(value("h:Reply-To"), Some("ada@example.com"));
    assert_eq!(value("html"), None, "no part for a page that is not there");
    for setting in ["o:tracking", "o:tracking-opens", "o:tracking-clicks"] {
        assert_eq!(value(setting), Some("no"), "{setting}");
    }
}

#[tokio::test]
async fn signs_of_a_form_add_nothing_to_a_mail() {
    let played = there(ACTIVE);
    let mut odd = mail("k-1");
    odd.subject = "50 % & more&to=x@example.com;bcc=y@example.com".to_owned();
    odd.text = "a=b&o:tracking=yes\nZeile zwei: ü".to_owned();
    let (subject, text) = (odd.subject.clone(), odd.text.clone());
    played.sender().send(&call(), odd).await.expect("a mail");
    let arrived = played.arrived();
    assert_eq!(arrived[0].to, ["bo@example.com"]);
    assert_eq!((&arrived[0].subject, &arrived[0].text), (&subject, &text));
}

#[tokio::test]
async fn a_domain_in_the_european_union_has_its_own_host() {
    let played = there(ACTIVE);
    let account = [
        (fields::API_KEY, KEY.to_owned()),
        (fields::DOMAIN, "News.Example.com".to_owned()),
        (fields::REGION, "EU".to_owned()),
    ];
    let sent = played.sender_for(&account).send(&call(), mail("k-1")).await;
    sent.expect("a mail it takes");
    assert_eq!(played.asked()[0].url.host_str(), Some(EU_HOST));
}

#[tokio::test]
async fn two_headers_with_one_name_never_leave() {
    let played = there(ACTIVE);
    let mut twice = mail("k-1");
    let header = |name, value| Header::new(name, value).expect("a header");
    twice.headers = vec![header("X-Part", "1"), header("x-part", "2")];
    let error = played.sender().send(&call(), twice).await;
    assert_eq!(error.expect_err("a refusal").code, "message_refused");
    assert_eq!(played.asked().len(), 0);
}

#[tokio::test]
async fn an_error_of_the_server_is_not_known_and_nothing_is_tried_again() {
    let played = there(ACTIVE);
    assert!(played.next(ServiceAnswer::Code("outcome_unknown", None)));
    let error = played.sender().send(&call(), mail("k-1")).await;
    let error = error.expect_err("an error of the server");
    let read = (&*error.code, error.kind);
    assert_eq!(read, ("outcome_unknown", Failure::Permanent));
    assert_eq!(played.asked().len(), 1);
}

#[test]
fn a_field_that_cannot_be_used_is_told_without_repeating_it() {
    let played = there(ACTIVE);
    let configured = |domain: &str, region: &str| {
        let account = [
            (fields::API_KEY, KEY.to_owned()),
            (fields::DOMAIN, domain.to_owned()),
            (fields::REGION, region.to_owned()),
        ];
        Mailgun.configured(&played.handle(&account))
    };
    for region in ["", "us", "EU"] {
        assert_eq!(configured(DOMAIN, region), Ok(()), "{region}");
    }
    let page = "https://mail.example.org";
    for (domain, region) in [(page, ""), ("ada@example.org", ""), (DOMAIN, "mars")] {
        let error = configured(domain, region).expect_err("no account");
        assert_eq!(error.kind, Failure::Halt);
        let told = format!("{} {}", error.log, error.person.expect("a sentence"));
        let typed = if region.is_empty() { domain } else { region };
        assert!(!told.contains(typed), "{told}");
    }
    assert!(configured("", "").is_err(), "a domain is needed");
}

#[tokio::test]
async fn without_a_signing_key_there_are_no_reports() {
    let event = event_of("delivered", "m-1", Some("k-1"), TEST_NOW);
    let request = signed(SIGNING_KEY, "token-1", &event, TEST_NOW);
    let account = [
        (fields::API_KEY, KEY.to_owned()),
        (fields::DOMAIN, DOMAIN.to_owned()),
    ];
    let sender = there(ACTIVE).sender_for(&account);
    let can = sender.describe(&call(), Nothing {}).await;
    let can = can.expect("a description");
    assert_eq!((can.reports.len(), can.callback), (0, None));
    let refused = sender.read_callback(&call(), request).await;
    assert_eq!(refused.expect_err("no proof").code, "callback_refused");
}

async fn read_at(token: &str, event: &Value, at: OffsetDateTime) -> Result<CallbackRead, String> {
    let request = signed(SIGNING_KEY, token, event, at);
    let read = there(ACTIVE).sender().read_callback(&call(), request).await;
    read.map_err(|error| error.log)
}

async fn read(event: &Value) -> CallbackRead {
    let read = read_at("token-1", event, TEST_NOW).await;
    read.expect("a proven request")
}

/// The signature does not cover the report. So one that was put in its place has the mark of the first one, and the sender
/// lets a mark count once.
#[tokio::test]
async fn a_report_put_in_the_place_of_another_has_its_mark() {
    let id = "m-1@news.example.com";
    let first = read(&event_of("delivered", id, Some("k-1"), TEST_NOW)).await;
    let second = read(&event_of("complained", id, Some("k-2"), TEST_NOW)).await;
    assert_ne!(first.reports[0].id, second.reports[0].id);
    assert!(first.counts_once.is_some());
    assert_eq!(first.counts_once, second.counts_once);
    let other = event_of("delivered", id, Some("k-1"), TEST_NOW);
    let other = read_at("token-2", &other, TEST_NOW).await;
    let other = other.expect("a proven request");
    assert_ne!(first.counts_once, other.counts_once);
    assert_eq!(first.reports, other.reports, "one report with a new token");
}

/// Its page promises an id that is unique within one day.
#[tokio::test]
async fn the_id_of_a_report_has_its_day() {
    let on = async |at| {
        let event = event_of("delivered", "m-1", Some("k-1"), at);
        read(&event).await.reports[0].id.clone()
    };
    let today = on(TEST_NOW).await;
    assert_eq!(today, on(TEST_NOW).await);
    assert_ne!(today, on(TEST_NOW - Duration::days(1)).await);
}

#[tokio::test]
async fn a_request_counts_for_the_hours_of_its_repeats() {
    let event = event_of("delivered", "m-1", Some("k-1"), TEST_NOW);
    let hours = Duration::hours(9);
    assert!(read_at("token-1", &event, TEST_NOW - hours).await.is_ok());
    let late = read_at("token-1", &event, TEST_NOW - hours - Duration::SECOND).await;
    assert_eq!(late.err().as_deref(), Some("time"));
    let unsigned = read_at("", &event, TEST_NOW).await;
    assert_eq!(unsigned.err().as_deref(), Some("signature"));
}

#[tokio::test]
async fn a_mail_from_elsewhere_is_named_by_its_id() {
    let (_, sent) = with_one_mail().await;
    let event = event_of("complained", sent.service_id.as_str(), None, TEST_NOW);
    let report = read(&event).await.reports.remove(0);
    assert_eq!(report.about, About::ServiceId(sent.service_id));
    assert_eq!(report.at, TEST_NOW, "the seconds without their fraction");
}

#[tokio::test]
async fn an_event_that_cannot_be_used_is_counted() {
    for part in ["id", "timestamp", "message"] {
        let mut event = event_as(ReportKind::Delivered, "m-1", None, TEST_NOW);
        event.as_object_mut().expect("fields").remove(part);
        let read = read(&event).await;
        assert_eq!((read.reports.len(), read.left_out), (0, 1), "{part}");
    }
    for (name, left_out) in [("accepted", 0), ("opened", 0), ("bounced_anew", 1), ("", 1)] {
        let read = read(&event_of(name, "m-1", Some("k-1"), TEST_NOW)).await;
        let counted = (read.reports.len(), read.left_out);
        assert_eq!(counted, (0, left_out), "{name}");
    }
}

#[tokio::test]
async fn only_what_is_said_of_the_address_is_one_for_good() {
    use ReportKind::{BouncedForGood, BouncedForNow, Delayed, Unsubscribed};
    let hard = json!({ "code": 550, "bounce-type": "hard", "enhanced-code": "5.1.1" });
    let soft = json!({ "code": 552, "bounce-type": "soft", "enhanced-code": "5.2.2" });
    let only_words = json!({ "code": 550, "message": "550 5.7.1 not wanted" });
    let nothing = json!({});
    for (severity, reason, status, kind, code) in [
        ("permanent", "bounce", &hard, BouncedForGood, Some("5.1.1")),
        ("permanent", "bounce", &soft, BouncedForNow, Some("5.2.2")),
        ("permanent", "bounce", &nothing, BouncedForGood, None),
        (
            "permanent",
            "suppress-bounce",
            &nothing,
            BouncedForGood,
            None,
        ),
        (
            "permanent",
            "suppress-complaint",
            &nothing,
            BouncedForGood,
            None,
        ),
        (
            "permanent",
            "suppress-unsubscribe",
            &nothing,
            Unsubscribed,
            None,
        ),
        ("permanent", "old", &nothing, BouncedForNow, None),
        (
            "permanent",
            "generic",
            &only_words,
            BouncedForNow,
            Some("5.7.1"),
        ),
        ("temporary", "espblock", &only_words, Delayed, None),
        ("temporary", "generic", &soft, Delayed, None),
    ] {
        let reports = read(&failed(severity, reason, status.clone()))
            .await
            .reports;
        assert_eq!(reports[0].kind, kind, "{severity} {reason}");
        assert_eq!(reports[0].code.as_deref(), code, "{severity} {reason}");
        assert!(reports[0].is_final);
    }
}

async fn domain_of(account: Account, name: &str) -> Result<DomainState, String> {
    let ask = DomainAsk {
        domain: DomainName::parse(name).expect("a domain"),
    };
    let state = there(account).sender().domain(&call(), ask).await;
    state.map_err(|error| error.code.into_owned())
}

#[tokio::test]
async fn only_the_records_of_mails_that_go_out_are_shown() {
    let state = domain_of(ACTIVE, DOMAIN).await.expect("a state");
    assert!(state.verified);
    let read = |one: &DnsRecord| (one.name.clone(), one.found.clone());
    let records: Vec<_> = state.records.iter().map(read).collect();
    let expected = [
        (DOMAIN.to_owned(), RecordFound::Found),
        (format!("k1._domainkey.{DOMAIN}"), RecordFound::Missing),
    ];
    assert_eq!(records, expected);
    let waits = domain_of(WAITING, DOMAIN).await;
    assert!(!waits.expect("a state").verified);
    let unknown = domain_of(Account::NoDomain, DOMAIN).await;
    let unknown = unknown.expect("a state");
    assert_eq!((unknown.verified, unknown.records.len()), (false, 0));
    let refused = domain_of(Account::OnlySends, DOMAIN).await;
    assert_eq!(refused.err().as_deref(), Some("key_may_not_read"));
}

/// Every mail is signed for the domain of the account, whatever other domains Mailgun knows.
#[tokio::test]
async fn only_the_domain_of_the_account_and_one_above_it_can_be_ready() {
    let ours = domain_of(ACTIVE, DOMAIN).await.expect("a state");
    let above = domain_of(ACTIVE, "example.com").await;
    assert_eq!(above, Ok(ours));
    for other in ["elsewhere.test", "more.news.example.com"] {
        let state = domain_of(ACTIVE, other).await.expect("a state");
        assert_eq!((state.verified, state.records.len()), (false, 0), "{other}");
        let note = state.note.expect("a sentence");
        assert!(note.contains(DOMAIN), "{note}");
    }
}

#[tokio::test]
async fn a_sender_outside_the_domain_of_the_account_is_refused_before_the_call() {
    let from = |address: &str| {
        let mut mail = mail("k-1");
        mail.from.address = Address::parse(address).expect("an address");
        mail
    };
    for fine in ["news@example.com", "ada@news.example.com"] {
        let sent = there(ACTIVE).sender().send(&call(), from(fine)).await;
        assert!(sent.is_ok(), "{fine}");
    }
    for outside in ["ada@elsewhere.test", "ada@more.news.example.com"] {
        let played = there(ACTIVE);
        let error = played.sender().send(&call(), from(outside)).await;
        let error = error.expect_err("a refusal");
        let read = (&*error.code, error.kind, played.asked().len());
        assert_eq!(read, ("domain_not_verified", Failure::Halt, 0));
        assert!(!error.log.contains('@'), "{}", error.log);
        assert!(error.person.is_some_and(|text| text.contains(DOMAIN)));
    }
}

/// It is a setting of the domain that a call cannot change, so the person reads of it in both places.
#[tokio::test]
async fn a_line_that_mailgun_adds_is_told() {
    let state = domain_of(Account::AddsALine, DOMAIN).await;
    let state = state.expect("a state");
    let told = state.note.expect("a sentence beside the records");
    let (seen, played) = check(Account::AddsALine).await;
    let Verified::Works { note: Some(note) } = seen else {
        panic!("it works: {seen:?}");
    };
    let words = "adds its own line to unsubscribe";
    assert!(told.contains(words) && note.contains(words), "{note}");
    let changes = |one: &HttpRequest| one.method != Method::Get;
    assert!(!played.asked().iter().any(changes), "it only asks");
    for nothing in [ACTIVE, WAITING] {
        let state = domain_of(nothing, DOMAIN).await.expect("a state");
        assert_eq!(state.note, None);
    }
}

async fn check(account: Account) -> (Verified, Played<support::MailgunThere>) {
    let played = there(account);
    let fields = [
        (fields::API_KEY, KEY.to_owned()),
        (fields::DOMAIN, DOMAIN.to_owned()),
    ];
    let seen = Mailgun.verify(played.handle(&fields)).await;
    (seen.expect("an answer"), played)
}

#[tokio::test]
async fn a_check_says_how_the_domain_stands() {
    for (account, sentence) in [
        (ACTIVE, "Mailgun sends for news.example.com."),
        (WAITING, "has not found the DNS records"),
        (Account::OnlySends, "It may only send"),
    ] {
        let (Verified::Works { note: Some(note) }, _) = check(account).await else {
            panic!("it works: {sentence}");
        };
        assert!(note.contains(sentence), "{note}");
    }
    for (account, words) in [
        (Account::With("disabled"), "switched this domain off"),
        (Account::NoDomain, "does not know this domain"),
        (Account::WrongKey, "refused the sign-in"),
    ] {
        let (Verified::Refused { sentence }, _) = check(account).await else {
            panic!("it does not work: {words}");
        };
        assert!(sentence.contains(words), "{sentence}");
    }
}

/// The question whether a key may send is a mail without a recipient and without anything else.
#[tokio::test]
async fn a_check_sends_no_mail() {
    for account in [ACTIVE, Account::OnlySends, Account::WrongKey] {
        let (_, played) = check(account).await;
        assert_eq!(played.calls(), 0);
        let asked = played.asked();
        assert!(asked.iter().all(|one| one.body.0.is_empty()));
    }
}
