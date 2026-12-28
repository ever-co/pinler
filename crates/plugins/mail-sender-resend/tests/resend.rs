// SPDX-License-Identifier: Apache-2.0
//! The plugin keeps the rules of a mail service over answers in the form of Resend's public documentation, and says what
//! its own answers mean. No test calls the service.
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
    About, DomainAsk, DomainName, Outgoing, RawRequest, RawValue, RecordFound, RecordKind,
    ReportKind, SendKey, SenderLine, SentMail, Stream,
};
use ever_pinler_mail_service::hmac_sha256;
use ever_pinler_mail_service::testing::{Answers, Played, Said, Service, Taken};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::outbound::{Bytes, HttpRequest, Method};
use ever_pinler_plugin_api::plugin::{Plugin, Verified, registration_problems};
use ever_pinler_plugin_mail_sender_resend::Resend;
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

const ANSWERS: &str = include_str!("../fixtures/answers.json");
const KEY: &str = "made-up-api-key";
/// What the signing secret holds, before it is packed.
const SIGNS: &[u8] = b"made-up signing secret";

/// What a key may do.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    Everything,
    OnlySends,
    /// Everything, in an account without a domain.
    NoDomains,
    /// Everything, in an account whose domain counts opens and links.
    Counts,
    /// Everything, and Resend does not answer for one domain.
    NoDetails,
}

struct ResendThere {
    answers: Answers,
    key: Key,
}

fn there(key: Key) -> Played<ResendThere> {
    Played::new(ResendThere {
        answers: Answers::from_file(ANSWERS),
        key,
    })
}

fn signing_secret() -> String {
    format!("whsec_{}", STANDARD.encode(SIGNS))
}

fn account(secret: &str) -> [(&'static str, String); 2] {
    [
        ("apiKey", KEY.to_owned()),
        ("signingSecret", secret.to_owned()),
    ]
}

fn header<'a>(request: &'a HttpRequest, name: &str) -> &'a str {
    let is_it = |(one, _): &&(String, String)| one == name;
    let found = request.headers.iter().find(is_it);
    found.map(|(_, value)| value.as_str()).expect("a header")
}

fn body_of(request: &HttpRequest) -> Value {
    serde_json::from_slice(&request.body.0).expect("a body in JSON")
}

fn text(value: &Value, name: &str) -> String {
    value[name].as_str().unwrap_or_default().to_owned()
}

/// The number Resend writes for a mail.
fn number_of(id: &str) -> String {
    format!("<{id}@mail.example.net>")
}

fn tag(body: &Value, name: &str) -> String {
    let tags = body["tags"].as_array().expect("tags");
    let found = tags.iter().find(|one| one["name"] == name);
    text(found.expect("a tag"), "value")
}

impl Service for ResendThere {
    fn plugin(&self) -> &dyn Plugin {
        &Resend
    }

    fn account(&self) -> Vec<(&'static str, String)> {
        account(&signing_secret()).to_vec()
    }

    fn answers(&self) -> &Answers {
        &self.answers
    }

    fn hands_over(&self, request: &HttpRequest) -> bool {
        request.method == Method::Post && request.url.path() == "/emails"
    }

    fn read(&self, request: &HttpRequest, number: usize) -> Taken {
        assert_eq!(header(request, "authorization"), format!("Bearer {KEY}"));
        let body = body_of(request);
        let key = tag(&body, "pinler-key");
        assert_eq!(header(request, "idempotency-key"), key, "the same key");
        let id = format!("m-{number}");
        let named = body["headers"].as_object().expect("headers");
        let value = |value: &Value| value.as_str().expect("a text").to_owned();
        let headers = named.iter().map(|(name, held)| (name.clone(), value(held)));
        let to = body["to"].as_array().expect("a list");
        let stream = match tag(&body, "pinler-stream").as_str() {
            "bulk" => Stream::Bulk,
            _ => Stream::Service,
        };
        Taken {
            key,
            mail: Arrived {
                to: to.iter().map(value).collect(),
                subject: text(&body, "subject"),
                text: text(&body, "text"),
                html: body["html"].as_str().map(str::to_owned),
                headers: headers.collect(),
                message_id: number_of(&id),
                stream,
            },
            id,
        }
    }

    fn refusal(&self, code: &str) -> Option<&'static str> {
        match code {
            "server_busy" => Some("busy"),
            "too_many_requests" => Some("too-many"),
            "message_refused" => Some("not-valid"),
            "recipient_refused" => Some("wrong-address"),
            "login_refused" => Some("wrong-key"),
            "account_stopped" => Some("test-mode"),
            "domain_not_verified" => Some("not-proven"),
            "out_of_credit" => Some("plan-used"),
            "outcome_unknown" => Some("another-text"),
            _ => None,
        }
    }

    fn other(&self, request: &HttpRequest, taken: &[Taken]) -> Said {
        assert_eq!(request.method, Method::Get, "nothing else is changed there");
        assert_eq!(header(request, "authorization"), format!("Bearer {KEY}"));
        if self.key == Key::OnlySends {
            return self.answers.give("only-sends", &[]);
        }
        let path = request.url.path();
        if let Some(id) = path.strip_prefix("/emails/") {
            if !taken.iter().any(|one| one.id == id) {
                return self.answers.give("not-there", &[]);
            }
            let number = number_of(id);
            let values = [("id", id), ("number", number.as_str())];
            return self.answers.give("mail", &values);
        }
        let is_second = request.url.query() == Some("limit=100&after=d-2");
        let name = match (path, self.key) {
            ("/domains", Key::NoDomains) => "no-domains",
            ("/domains", _) if is_second => "more-domains",
            ("/domains", _) => "domains",
            ("/domains/d-3", _) => "domain",
            ("/domains/d-1", Key::Counts) => "counts",
            ("/domains/d-1", Key::NoDetails) => "busy",
            ("/domains/d-1", _) => "counts-nothing",
            _ => panic!("nobody asks for {path}"),
        };
        self.answers.give(name, &[])
    }

    fn knows_keys(&self) -> bool {
        true
    }

    fn asks_for_pauses(&self) -> bool {
        true
    }

    fn domain(&self) -> Option<DomainName> {
        Some(domain("news.example.com"))
    }

    fn request(&self, about: TellAbout<'_>, taken: &Taken) -> Option<RawRequest> {
        let body = match about.kind {
            ToldKind::Report(kind) => told_as(kind, taken, about.at),
            ToldKind::Opened => told_of("email.opened", taken, about.at),
            ToldKind::Unknown => {
                json!({ "type": "contact.created", "created_at": at(about.at), "data": { "id": "c-1" } })
            }
            ToldKind::MailIn => return None,
            ToldKind::Unreadable => return Some(signed(b"{ this is".to_vec(), SIGNS, about.at)),
        };
        Some(signed(body.to_string().into_bytes(), SIGNS, about.at))
    }

    fn broken(
        &self,
        mut request: RawRequest,
        fault: FaultyRequest,
        time: OffsetDateTime,
    ) -> Option<RawRequest> {
        match fault {
            FaultyRequest::ChangedByte => request.body.0[2] ^= 1,
            FaultyRequest::MissingHeader => {
                request.headers.retain(|one| one.name != "svix-timestamp");
            }
            FaultyRequest::OtherSecret => return Some(signed(request.body.0, b"another", time)),
        }
        Some(request)
    }

    fn secrets(&self) -> Vec<String> {
        let packed = STANDARD.encode(SIGNS);
        vec![KEY.to_owned(), signing_secret(), packed]
    }
}

/// A request as Svix makes it. Its id follows from the body, so a repeated one has the same.
fn signed(body: Vec<u8>, secret: &[u8], time: OffsetDateTime) -> RawRequest {
    let id = format!("msg_{}", body.len());
    let seconds = time.unix_timestamp().to_string();
    let parts = [id.as_bytes(), b".", seconds.as_bytes(), b".", &body];
    let sum = hmac_sha256(secret, &parts).expect("a sum");
    let signature = format!("v1,{}", STANDARD.encode(sum));
    let headers = [
        ("svix-id", id),
        ("svix-timestamp", seconds),
        ("svix-signature", signature),
    ];
    let header = |(name, value): (&str, String)| RawValue {
        name: name.to_owned(),
        value,
    };
    RawRequest {
        headers: headers.map(header).to_vec(),
        query: Vec::new(),
        body: Bytes(body),
    }
}

fn at(time: OffsetDateTime) -> String {
    time.format(&Rfc3339).expect("a time")
}

fn told_of(kind: &str, taken: &Taken, time: OffsetDateTime) -> Value {
    json!({
        "type": kind,
        "created_at": at(time),
        "data": {
            "email_id": taken.id,
            "message_id": number_of(&taken.id),
            "to": ["somebody"],
            "tags": { "pinler-key": taken.key },
        },
    })
}

fn told_as(kind: ReportKind, taken: &Taken, time: OffsetDateTime) -> Value {
    let bounced = |kind: &str| {
        let mut body = told_of("email.bounced", taken, time);
        body["data"]["bounce"] = json!({
            "type": kind,
            "subType": "General",
            "message": "The server of somebody refused the mail.",
            "diagnosticCode": ["smtp; 550 5.1.1 somebody is not known here"],
        });
        body
    };
    match kind {
        ReportKind::Delivered => told_of("email.delivered", taken, time),
        ReportKind::Delayed => told_of("email.delivery_delayed", taken, time),
        ReportKind::BouncedForGood => bounced("Permanent"),
        ReportKind::BouncedForNow => bounced("Transient"),
        ReportKind::Complained => told_of("email.complained", taken, time),
        ReportKind::Unsubscribed | ReportKind::Clicked => panic!("Resend sends no {kind:?}"),
    }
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
async fn with_one_mail() -> (Played<ResendThere>, SentMail) {
    let played = there(Key::Everything);
    let sent = played.sender().send(&call(), mail("k-1")).await;
    (played, sent.expect("a mail it takes"))
}

fn taken(played: &Played<ResendThere>, sent: &SentMail) -> Taken {
    Taken {
        id: sent.service_id.as_str().to_owned(),
        key: "k-1".to_owned(),
        mail: played.arrived()[0].clone(),
    }
}

async fn report_of(
    played: &Played<ResendThere>,
    body: &Value,
) -> ever_pinler_mail_sender_api::Report {
    let request = signed(body.to_string().into_bytes(), SIGNS, TEST_NOW);
    let read = played.sender().read_callback(&call(), request).await;
    read.expect("a proven request").reports.remove(0)
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_mail_service() {
    conformance::sender(&there(Key::Everything)).await;
}

#[test]
fn the_manifest_is_sound_and_matches_what_is_registered() {
    assert_eq!(registration_problems(&Resend), Vec::<String>::new());
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    let manifest = Resend.manifest();
    assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    assert!(!manifest.fake);
    let key = ["apiKey"].into_iter().collect();
    assert!(manifest.credentials.is_complete(&key));
    let fields = manifest.credentials.fields.iter();
    let variables = fields.filter(|one| one.variable.is_some());
    assert_eq!(variables.count(), 0, "no account of the operator stands in");
}

#[tokio::test]
async fn a_mail_goes_out_once_and_its_number_is_read_back() {
    let (played, sent) = with_one_mail().await;
    let asked = played.asked();
    let paths: Vec<&str> = asked.iter().map(|one| one.url.path()).collect();
    assert_eq!(paths, ["/emails", "/emails/m-1"]);
    let body = body_of(&asked[0]);
    assert_eq!(
        body["from"],
        "\"Ada, \\\"the\\\" editor\" <news@example.com>"
    );
    assert_eq!(body["reply_to"], "ada@example.com");
    assert_eq!(body.get("html"), None);
    assert_eq!(sent.message_id.as_str(), "<m-1@mail.example.net>");
}

#[tokio::test]
async fn a_key_that_only_sends_names_our_number_and_says_what_is_missing() {
    let played = there(Key::OnlySends);
    let sender = played.sender();
    let sent = sender
        .send(&call(), mail("k-1"))
        .await
        .expect("a mail it takes");
    assert_eq!(sent.message_id, mail("k-1").message_id);
    let ask = DomainAsk {
        domain: domain("news.example.com"),
    };
    let error = sender.domain(&call(), ask).await.expect_err("no answer");
    assert_eq!(
        (&*error.code, error.kind),
        ("key_may_not_read", Failure::Permanent)
    );
    assert!(
        error
            .person
            .is_some_and(|text| text.contains("full access"))
    );
}

#[tokio::test]
async fn another_text_under_the_same_key_is_no_new_mail() {
    let played = there(Key::Everything);
    assert!(played.next(ServiceAnswer::Code("outcome_unknown", None)));
    let refused = played.sender().send(&call(), mail("k-1")).await;
    let error = refused.expect_err("another text under this key");
    assert_eq!(
        (&*error.code, error.kind),
        ("outcome_unknown", Failure::Permanent)
    );
    assert_eq!(played.asked().len(), 1, "it is not tried again");
}

#[tokio::test]
async fn two_headers_with_one_name_never_leave() {
    let played = there(Key::Everything);
    let mut twice = mail("k-1");
    let header = |name, value| Header::new(name, value).expect("a header");
    twice.headers = vec![header("X-Part", "1"), header("x-part", "2")];
    let error = played
        .sender()
        .send(&call(), twice)
        .await
        .expect_err("twice");
    assert_eq!(error.code, "message_refused");
    assert_eq!(played.asked().len(), 0);
}

#[tokio::test]
async fn without_a_signing_secret_there_are_no_reports() {
    let played = there(Key::Everything);
    let sender = played.sender_for(&account(""));
    let can = sender
        .describe(&call(), Nothing {})
        .await
        .expect("a description");
    assert_eq!((can.reports.len(), can.callback), (0, None));
    let request = signed(b"{}".to_vec(), b"nothing", TEST_NOW);
    let refused = sender
        .read_callback(&call(), request)
        .await
        .expect_err("no proof");
    assert_eq!(refused.code, "callback_refused");
}

#[test]
fn something_else_in_the_place_of_the_secret_is_told() {
    let played = there(Key::Everything);
    let configured = |secret: &str| Resend.configured(&played.handle(&account(secret)));
    assert_eq!(configured(&signing_secret()), Ok(()));
    assert_eq!(configured(""), Ok(()));
    for wrong in ["made-up", "whsec_", "whsec_not base64"] {
        let error = configured(wrong).expect_err(wrong);
        assert!(error.person.is_some_and(|text| text.contains("whsec_")));
        assert!(!error.log.contains("made-up"));
    }
    let no_key = Resend.configured(&played.handle(&[])).expect_err("no key");
    assert_eq!(no_key.code, "login_refused");
}

#[tokio::test]
async fn the_records_of_a_domain_are_the_ones_sending_needs() {
    let played = there(Key::Everything);
    let ask = |name| DomainAsk {
        domain: domain(name),
    };
    let sender = played.sender();
    let state = sender
        .domain(&call(), ask("news.example.com"))
        .await
        .expect("a state");
    let records: Vec<_> = state
        .records
        .iter()
        .map(|one| {
            (
                one.kind,
                one.name.as_str(),
                one.value.as_str(),
                one.found.clone(),
            )
        })
        .collect();
    let send = "send.news.example.com";
    let key = "resend._domainkey.news.example.com";
    let spf = "v=spf1 include:example.net ~all";
    let expected = [
        (
            RecordKind::Mx,
            send,
            "10 feedback.example.net",
            RecordFound::Found,
        ),
        (RecordKind::Txt, send, spf, RecordFound::Missing),
        (RecordKind::Txt, key, "p=made-up", RecordFound::Missing),
    ];
    assert_eq!(records, expected);
    let unknown = sender
        .domain(&call(), ask("elsewhere.test"))
        .await
        .expect("a state");
    assert!(!unknown.verified, "a domain it does not know");
    assert_eq!(unknown.records.len(), 0);
}

/// Both are settings of the domain, so a mail cannot switch them off.
#[tokio::test]
async fn what_resend_counts_stands_beside_the_records() {
    let note = async |key| {
        let ask = DomainAsk {
            domain: domain("example.org"),
        };
        let state = there(key).sender().domain(&call(), ask).await;
        state.expect("a state").note
    };
    assert_eq!(note(Key::Everything).await, None);
    let told = note(Key::Counts).await.expect("a sentence");
    assert!(told.contains("counts opens"), "{told}");
}

#[tokio::test]
async fn a_report_names_the_mail_the_reason_and_its_own_id() {
    let (played, sent) = with_one_mail().await;
    let taken = taken(&played, &sent);
    let body = told_as(ReportKind::BouncedForGood, &taken, TEST_NOW);
    let report = report_of(&played, &body).await;
    assert_eq!(report.code.as_deref(), Some("5.1.1"));
    assert_eq!(
        report.id.as_str(),
        format!("msg_{}", body.to_string().len())
    );
    assert_eq!(report.at, TEST_NOW);
    let mut elsewhere = body;
    elsewhere["data"]["tags"] = Value::Null;
    elsewhere["data"]["bounce"]["diagnosticCode"] = Value::Null;
    let report = report_of(&played, &elsewhere).await;
    assert_eq!(report.about, About::ServiceId(sent.service_id));
    assert_eq!(report.code, None);
}

#[tokio::test]
async fn a_report_that_cannot_be_used_is_counted() {
    let (played, sent) = with_one_mail().await;
    let taken = taken(&played, &sent);
    let mut no_mail = told_as(ReportKind::BouncedForGood, &taken, TEST_NOW);
    no_mail["data"]["tags"] = Value::Null;
    no_mail["data"]["email_id"] = Value::Null;
    for (body, left_out) in [
        (no_mail, 1),
        (told_of("email.bounced_anew", &taken, TEST_NOW), 1),
        (told_of("email.sent", &taken, TEST_NOW), 0),
        (told_of("domain.updated", &taken, TEST_NOW), 0),
    ] {
        let request = signed(body.to_string().into_bytes(), SIGNS, TEST_NOW);
        let read = played.sender().read_callback(&call(), request).await;
        let read = read.expect("a proven request");
        let counted = (read.reports.len(), read.left_out);
        assert_eq!(counted, (0, left_out), "{}", body["type"]);
    }
}

#[tokio::test]
async fn a_mail_resend_kept_back_is_told_for_what_it_is() {
    let (played, sent) = with_one_mail().await;
    let taken = taken(&played, &sent);
    for (kind, expected) in [
        ("email.suppressed", ReportKind::BouncedForGood),
        ("email.failed", ReportKind::BouncedForNow),
    ] {
        let report = report_of(&played, &told_of(kind, &taken, TEST_NOW)).await;
        assert_eq!((report.kind, report.is_final), (expected, true), "{kind}");
    }
}

#[tokio::test]
async fn a_check_says_what_the_key_may_do() {
    let check = async |key| {
        let host = there(key).handle(&account(""));
        let answer = Resend.verify(host).await.expect("an answer");
        let Verified::Works { note } = answer else {
            panic!("it works: {answer:?}");
        };
        note.expect("a note")
    };
    for quiet in [Key::Everything, Key::NoDetails] {
        assert_eq!(check(quiet).await, "Resend sends for example.org.");
    }
    let counts = check(Key::Counts).await;
    let words = "counts opens and changes the links in your e-mails from example.org";
    assert!(counts.contains(words), "{counts}");
    let no_domain = check(Key::NoDomains).await;
    assert!(no_domain.contains("No domain is verified"), "{no_domain}");
    let only_sends = check(Key::OnlySends).await;
    assert!(only_sends.contains("may only send"), "{only_sends}");
}
