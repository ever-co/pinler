// SPDX-License-Identifier: Apache-2.0
//! The plugin keeps the rules of a mail service over answers in the form of Postmark's public documentation, and says
//! what its own answers mean. No test calls the service.
#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::contract::{Call, Failure, Nothing};
use ever_pinler_mail_api::{Address, Header, MessageId};
use ever_pinler_mail_sender_api::testing::{
    Arrived, Bench, FaultyRequest, ServiceAnswer, TellAbout, ToldKind, conformance,
};
use ever_pinler_mail_sender_api::{
    About, CallbackProof, DomainAsk, DomainName, FindAsk, Found, LookUp, Outgoing, RawRequest,
    RawValue, RecordFound, RecordKind, ReportKind, SendKey, SenderLine, SentMail, Stream,
};
use ever_pinler_mail_service::testing::{Answers, Played, Said, Service, Taken};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::outbound::{Bytes, HttpRequest, Method};
use ever_pinler_plugin_api::plugin::{Plugin, Verified, registration_problems};
use ever_pinler_plugin_mail_sender_postmark::Postmark;
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

const ANSWERS: &str = include_str!("../fixtures/answers.json");
const TOKEN: &str = "made-up-server-token";
const ACCOUNT_TOKEN: &str = "made-up-account-token";
const USER: &str = "pinler";
const PASSWORD: &str = "made-up-report-word";

/// Postmark, with what it says of the server and of the stream for many.
struct PostmarkThere {
    answers: Answers,
    delivery: &'static str,
    handling: &'static str,
}

fn there() -> PostmarkThere {
    PostmarkThere {
        answers: Answers::from_file(ANSWERS),
        delivery: "Live",
        handling: "Custom",
    }
}

fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value[name].as_str().unwrap_or_default()
}

fn body_of(request: &HttpRequest) -> Value {
    serde_json::from_slice(&request.body.0).expect("a body in JSON")
}

fn has_header(request: &HttpRequest, name: &str, value: &str) -> bool {
    let is_it = |(header, held): &(String, String)| header == name && held == value;
    request.headers.iter().any(is_it)
}

fn stream_word(stream: Stream) -> &'static str {
    match stream {
        Stream::Service => "outbound",
        Stream::Bulk => "broadcast",
    }
}

impl Service for PostmarkThere {
    fn plugin(&self) -> &dyn Plugin {
        &Postmark
    }

    fn account(&self) -> Vec<(&'static str, String)> {
        let fields = [
            ("serverToken", TOKEN),
            ("reportUser", USER),
            ("reportPassword", PASSWORD),
            ("accountToken", ACCOUNT_TOKEN),
        ];
        fields
            .map(|(name, value)| (name, value.to_owned()))
            .to_vec()
    }

    fn answers(&self) -> &Answers {
        &self.answers
    }

    fn hands_over(&self, request: &HttpRequest) -> bool {
        request.method == Method::Post && request.url.path() == "/email"
    }

    fn read(&self, request: &HttpRequest, number: usize) -> Taken {
        assert!(has_header(request, "x-postmark-server-token", TOKEN));
        let body = body_of(request);
        assert_eq!(body["TrackOpens"], false, "opens are not counted");
        assert_eq!(body["TrackLinks"], "None", "links are not counted");
        let headers = body["Headers"].as_array().cloned().unwrap_or_default();
        let headers = headers
            .iter()
            .map(|one| (text(one, "Name").to_owned(), text(one, "Value").to_owned()));
        let (own, more): (Vec<_>, Vec<_>) =
            headers.partition(|(name, _)| ["Message-ID", "X-PM-KeepID"].contains(&name.as_str()));
        let stream = [Stream::Service, Stream::Bulk]
            .into_iter()
            .find(|one| stream_word(*one) == text(&body, "MessageStream"));
        Taken {
            id: format!("m-{number}"),
            key: text(&body["Metadata"], "pinler-key").to_owned(),
            mail: Arrived {
                to: vec![text(&body, "To").to_owned()],
                subject: text(&body, "Subject").to_owned(),
                text: text(&body, "TextBody").to_owned(),
                html: body["HtmlBody"].as_str().map(str::to_owned),
                headers: more,
                message_id: own[0].1.clone(),
                stream: stream.expect("one of the two streams"),
            },
        }
    }

    fn refusal(&self, code: &str) -> Option<&'static str> {
        match code {
            "server_busy" => Some("pause"),
            "too_many_requests" => Some("too-many"),
            "message_refused" => Some("not-valid"),
            "recipient_refused" => Some("wrong-address"),
            "recipient_blocked_there" => Some("inactive"),
            "login_refused" => Some("token"),
            "account_stopped" => Some("test-mode"),
            "domain_not_verified" => Some("not-proven"),
            "out_of_credit" => Some("no-credit"),
            _ => None,
        }
    }

    fn other(&self, request: &HttpRequest, _: &[Taken]) -> Said {
        assert_eq!(request.method, Method::Get, "nothing else is changed there");
        let path = request.url.path();
        if path.starts_with("/domains") {
            assert!(has_header(
                request,
                "x-postmark-account-token",
                ACCOUNT_TOKEN
            ));
        } else {
            assert!(has_header(request, "x-postmark-server-token", TOKEN));
        }
        match path {
            "/server" => {
                let values = [("delivery", self.delivery), ("token", TOKEN)];
                self.answers.give("server", &values)
            }
            "/message-streams/broadcast" => {
                let values = [("handling", self.handling)];
                self.answers.give("stream", &values)
            }
            "/domains" => self.answers.give("domains", &[]),
            "/domains/42" => self.answers.give("domain", &[]),
            _ => panic!("nobody asks for {path}"),
        }
    }

    fn asks_for_pauses(&self) -> bool {
        false
    }

    fn domain(&self) -> Option<DomainName> {
        Some(domain("news.example.com"))
    }

    fn request(&self, about: TellAbout<'_>, taken: &Taken) -> Option<RawRequest> {
        let body = match about.kind {
            ToldKind::Report(kind) => told_as(kind, taken, about.at),
            ToldKind::Opened => told_of("Open", taken, &json!({ "FirstOpen": true })),
            ToldKind::Unknown => told_of("Click", taken, &json!({})),
            ToldKind::MailIn => return None,
            ToldKind::Unreadable => return Some(with_password(b"{ this is".to_vec(), PASSWORD)),
        };
        Some(with_password(body.to_string().into_bytes(), PASSWORD))
    }

    fn broken(
        &self,
        request: RawRequest,
        fault: FaultyRequest,
        _: OffsetDateTime,
    ) -> Option<RawRequest> {
        match fault {
            // A password covers no byte of the body.
            FaultyRequest::ChangedByte => None,
            FaultyRequest::MissingHeader => Some(RawRequest {
                headers: Vec::new(),
                ..request
            }),
            FaultyRequest::OtherSecret => Some(with_password(request.body.0, "another-word")),
        }
    }

    fn secrets(&self) -> Vec<String> {
        [TOKEN, ACCOUNT_TOKEN, PASSWORD].map(str::to_owned).to_vec()
    }
}

fn with_password(body: Vec<u8>, password: &str) -> RawRequest {
    let packed = STANDARD.encode(format!("{USER}:{password}"));
    RawRequest {
        headers: vec![RawValue {
            name: "Authorization".to_owned(),
            value: format!("Basic {packed}"),
        }],
        query: Vec::new(),
        body: Bytes(body),
    }
}

/// A request of Postmark about this mail, with what this kind of request adds.
fn told_of(record: &str, taken: &Taken, more: &Value) -> Value {
    let mut body = json!({
        "RecordType": record,
        "MessageStream": stream_word(taken.mail.stream),
        "ServerID": 7,
        "MessageID": taken.id,
        "Metadata": { "pinler-key": taken.key },
    });
    for (name, value) in more.as_object().expect("an object") {
        body[name] = value.clone();
    }
    body
}

fn at(time: OffsetDateTime) -> String {
    time.format(&Rfc3339).expect("a time")
}

fn told_as(kind: ReportKind, taken: &Taken, time: OffsetDateTime) -> Value {
    let time = at(time);
    let bounce = |number: u32, kind: &str| {
        let details = "smtp;550 5.1.1 somebody is not known here";
        json!({ "ID": number, "Type": kind, "Details": details, "BouncedAt": time, "Inactive": true })
    };
    match kind {
        ReportKind::Delivered => told_of("Delivery", taken, &json!({ "DeliveredAt": time })),
        ReportKind::Delayed => told_of("Bounce", taken, &bounce(1, "Transient")),
        ReportKind::BouncedForGood => told_of("Bounce", taken, &bounce(2, "HardBounce")),
        ReportKind::BouncedForNow => told_of("Bounce", taken, &bounce(3, "SoftBounce")),
        ReportKind::Complained => told_of("SpamComplaint", taken, &bounce(4, "SpamComplaint")),
        ReportKind::Unsubscribed => told_of("SubscriptionChange", taken, &left("Recipient", &time)),
        ReportKind::Clicked => panic!("Postmark is told to count no links"),
    }
}

fn left(origin: &str, time: &str) -> Value {
    json!({
        "ChangedAt": time,
        "Origin": origin,
        "SuppressSending": true,
        "SuppressionReason": "ManualSuppression",
    })
}

fn domain(name: &str) -> DomainName {
    DomainName::parse(name).expect("a domain")
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn mail(key: &str) -> Outgoing {
    let address = |text| Address::parse(text).expect("an address");
    Outgoing {
        key: SendKey::parse(key).expect("a key"),
        message_id: MessageId::new(key, "example.com").expect("a number"),
        from: SenderLine {
            name: Some("Ada, \"the\" editor".to_owned()),
            address: address("news@example.com"),
        },
        to: address("bo@example.com"),
        reply_to: Some(address("ada@example.com")),
        subject: "News".to_owned(),
        text: "One line.".to_owned(),
        html: None,
        headers: Vec::new(),
        stream: Stream::Service,
    }
}

/// A mail the service took, and the bench that has it.
async fn with_one_mail(there: PostmarkThere) -> (Played<PostmarkThere>, SentMail) {
    let played = Played::new(there);
    let sent = played.sender().send(&call(), mail("k-1")).await;
    (played, sent.expect("a mail it takes"))
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_mail_service() {
    conformance::sender(&Played::new(there())).await;
}

#[test]
fn the_manifest_is_sound_and_matches_what_is_registered() {
    assert_eq!(registration_problems(&Postmark), Vec::<String>::new());
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    let manifest = Postmark.manifest();
    assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    assert!(!manifest.fake);
    let token = ["serverToken"].into_iter().collect();
    assert!(manifest.credentials.is_complete(&token));
    let variables = manifest
        .credentials
        .fields
        .iter()
        .filter(|one| one.variable.is_some());
    assert_eq!(variables.count(), 0, "no account of the operator stands in");
}

#[tokio::test]
async fn a_mail_goes_out_once_with_everything_in_it() {
    let (played, _) = with_one_mail(there()).await;
    let asked = played.asked();
    assert_eq!(asked.len(), 1);
    let body = body_of(&asked[0]);
    assert_eq!(
        body["From"],
        "\"Ada, \\\"the\\\" editor\" <news@example.com>"
    );
    assert_eq!(body["ReplyTo"], "ada@example.com");
    assert_eq!(
        body["Headers"][1],
        json!({ "Name": "X-PM-KeepID", "Value": "true" })
    );
    assert_eq!(body.get("HtmlBody"), None);
}

#[tokio::test]
async fn the_streams_have_the_names_of_the_account() {
    let played = Played::new(there());
    let account = [
        ("serverToken", TOKEN.to_owned()),
        ("serviceStream", " broadcast ".to_owned()),
    ];
    let sender = played.sender_for(&account);
    sender
        .send(&call(), mail("k-1"))
        .await
        .expect("a mail it takes");
    assert_eq!(body_of(&played.asked()[0])["MessageStream"], "broadcast");
}

#[tokio::test]
async fn without_a_password_there_are_no_reports_and_without_an_account_token_no_records() {
    let played = Played::new(there());
    let sender = played.sender_for(&[("serverToken", TOKEN.to_owned())]);
    let can = sender
        .describe(&call(), Nothing {})
        .await
        .expect("a description");
    assert_eq!((can.reports.len(), can.callback), (0, None));
    assert!(!can.checks_domains);
    let ask = DomainAsk {
        domain: domain("news.example.com"),
    };
    let state = sender.domain(&call(), ask).await.expect("a state");
    assert!(state.verified && state.records.is_empty());
    let request = with_password(b"{}".to_vec(), "");
    let refused = sender
        .read_callback(&call(), request)
        .await
        .expect_err("no proof");
    assert_eq!(refused.code, "callback_refused");
    assert_eq!(played.asked().len(), 0);
}

#[tokio::test]
async fn half_of_a_proof_is_not_enough() {
    let played = Played::new(there());
    let half = [
        ("serverToken", TOKEN.to_owned()),
        ("reportUser", USER.to_owned()),
    ];
    let refused = Postmark
        .configured(&played.handle(&half))
        .expect_err("half");
    assert!(
        refused
            .person
            .is_some_and(|text| text.contains("both, or neither"))
    );
    let whole = played.handle(&there().account());
    assert_eq!(Postmark.configured(&whole), Ok(()));
    let no_token = Postmark
        .configured(&played.handle(&[]))
        .expect_err("no token");
    assert_eq!(no_token.code, "login_refused");
}

/// How soon its search knows a mail stands nowhere, so a mail it does not find yet would go out twice.
#[tokio::test]
async fn nobody_is_told_that_a_mail_did_not_go_out() {
    let (played, _) = with_one_mail(there()).await;
    let can = played.sender().describe(&call(), Nothing {}).await;
    assert_eq!(can.expect("a description").look_up, LookUp::CannotSay);
    let ask = FindAsk {
        key: SendKey::parse("k-1").expect("a key"),
        since: TEST_NOW,
    };
    let found = played.sender().find(&call(), ask).await;
    assert_eq!(found, Ok(Found::CannotSay));
    assert_eq!(played.asked().len(), 1, "only the mail");
}

#[tokio::test]
async fn a_pause_of_the_service_lets_a_mail_wait() {
    let played = Played::new(there());
    assert!(played.next(ServiceAnswer::Code("server_busy", None)));
    let busy = played
        .sender()
        .send(&call(), mail("k-1"))
        .await
        .expect_err("busy");
    assert_eq!((busy.kind, busy.wait_seconds), (Failure::Retry, None));
    assert_eq!(busy.log, "Postmark: status 503, 100");
}

#[tokio::test]
async fn the_records_of_a_domain_are_the_ones_postmark_wants() {
    let sender = Played::new(there()).sender();
    let ask = |name| DomainAsk {
        domain: domain(name),
    };
    let state = sender
        .domain(&call(), ask("news.example.com"))
        .await
        .expect("a state");
    let records: Vec<_> = state
        .records
        .iter()
        .map(|one| (one.kind, one.name.as_str(), one.found.clone()))
        .collect();
    let key = "20260301._domainkey.news.example.com";
    let expected = [
        (RecordKind::Txt, key, RecordFound::Missing),
        (
            RecordKind::Cname,
            "bounce.news.example.com",
            RecordFound::Found,
        ),
    ];
    assert_eq!(records, expected);
    let unknown = sender
        .domain(&call(), ask("example.net"))
        .await
        .expect("a state");
    assert!(!unknown.verified, "a domain it does not know");
    assert_eq!(unknown.records.len(), 0);
}

#[tokio::test]
async fn only_a_person_who_leaves_is_told_on() {
    let (played, sent) = with_one_mail(there()).await;
    let taken = Taken {
        id: sent.service_id.as_str().to_owned(),
        key: "k-1".to_owned(),
        mail: played.arrived()[0].clone(),
    };
    let time = at(TEST_NOW);
    let mut back = left("Recipient", &time);
    back["SuppressSending"] = json!(false);
    let mut after_a_bounce = left("Recipient", &time);
    after_a_bounce["SuppressionReason"] = json!("HardBounce");
    let quiet = [
        left("Customer", &time),
        left("Admin", &time),
        back,
        after_a_bounce,
    ];
    for more in quiet {
        let body = told_of("SubscriptionChange", &taken, &more).to_string();
        let request = with_password(body.into_bytes(), PASSWORD);
        let read = played.sender().read_callback(&call(), request).await;
        let read = read.expect("a proven request");
        assert_eq!((read.reports.len(), read.left_out), (0, 0), "{more}");
    }
}

#[tokio::test]
async fn a_report_that_cannot_be_used_is_counted() {
    let (played, sent) = with_one_mail(there()).await;
    let taken = Taken {
        id: sent.service_id.as_str().to_owned(),
        key: "k-1".to_owned(),
        mail: played.arrived()[0].clone(),
    };
    let time = at(TEST_NOW);
    let new_kind = json!({ "ID": 9, "Type": "BouncedAnew", "BouncedAt": time });
    let no_time = json!({ "ID": 9, "Type": "HardBounce" });
    let only_an_answer = json!({ "ID": 9, "Type": "AutoResponder", "BouncedAt": time });
    for (record, more, left_out) in [
        ("Bounce", new_kind, 1),
        ("Bounce", no_time, 1),
        ("Something", json!({}), 1),
        ("Bounce", only_an_answer, 0),
    ] {
        let body = told_of(record, &taken, &more).to_string();
        let request = with_password(body.into_bytes(), PASSWORD);
        let read = played.sender().read_callback(&call(), request).await;
        let read = read.expect("a proven request");
        let counted = (read.reports.len(), read.left_out);
        assert_eq!(counted, (0, left_out), "{more}");
    }
}

#[tokio::test]
async fn a_report_names_the_reason_and_a_mail_from_elsewhere_its_id() {
    let (played, sent) = with_one_mail(there()).await;
    let about = TellAbout {
        kind: ToldKind::Report(ReportKind::BouncedForGood),
        mail: &sent,
        at: TEST_NOW,
    };
    let request = played.request(about).expect("a bounce");
    let read = played
        .sender()
        .read_callback(&call(), request.clone())
        .await;
    let report = read.expect("a proven request").reports.remove(0);
    assert_eq!(report.code.as_deref(), Some("5.1.1"));
    assert_eq!(report.id.as_str(), "bounce:2");
    assert_eq!(report.at, TEST_NOW);
    let mut elsewhere: Value = serde_json::from_slice(&request.body.0).expect("JSON");
    elsewhere["Metadata"] = json!({});
    let request = with_password(elsewhere.to_string().into_bytes(), PASSWORD);
    let read = played.sender().read_callback(&call(), request).await;
    let report = read.expect("a proven request").reports.remove(0);
    assert_eq!(report.about, About::ServiceId(sent.service_id));
    let can = played.sender().describe(&call(), Nothing {}).await;
    let proof = can.expect("a description").callback;
    assert_eq!(proof, Some(CallbackProof::SharedSecret));
}

#[tokio::test]
async fn a_check_names_the_server_and_what_postmark_adds() {
    let check = async |there: PostmarkThere| {
        let played = Played::new(there);
        let host = played.handle(&[("serverToken", TOKEN.to_owned())]);
        Postmark.verify(host).await.expect("an answer")
    };
    let note = |verified| match verified {
        Verified::Works { note } => note.unwrap_or_default(),
        other => panic!("it works: {other:?}"),
    };
    let live = note(check(there()).await);
    assert_eq!(live, "The token belongs to the server News of Acme.");
    let adds = PostmarkThere {
        handling: "Postmark",
        ..there()
    };
    let adds = note(check(adds).await);
    assert!(adds.contains("adds its own line"), "{adds}");
    let sandbox = PostmarkThere {
        delivery: "Sandbox",
        ..there()
    };
    let Verified::Refused { sentence } = check(sandbox).await else {
        panic!("a sandbox delivers nothing");
    };
    assert!(sentence.contains("is a sandbox"), "{sentence}");
    assert!(!sentence.contains(TOKEN));
}

#[tokio::test]
async fn two_headers_with_one_name_never_leave() {
    let played = Played::new(there());
    let mut twice = mail("k-1");
    let header = |name, value| Header::new(name, value).expect("a header");
    twice.headers = vec![header("X-Part", "1"), header("x-part", "2")];
    let error = played.sender().send(&call(), twice).await;
    assert_eq!(error.expect_err("a refusal").code, "message_refused");
    assert_eq!(played.asked().len(), 0);
}
