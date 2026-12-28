// SPDX-License-Identifier: Apache-2.0
//! The first mail service of `docs/plugins.md`, on one page. It keeps every rule of the suite, against a made-up server.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_mail_sender_api::failure::{callback_refused, codes, failed, notes_the_address};
use ever_pinler_mail_sender_api::testing::{
    Arrived, Bench, FaultyRequest, ServiceAnswer, TellAbout, conformance,
};
use ever_pinler_mail_sender_api::{
    CallbackRead, DomainAsk, DomainName, DomainState, FindAsk, Found, LookUp, MailSender, Outgoing,
    RawRequest, Repeats, SenderDescription, SentMail, ServiceId, Stream,
};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::{
    BodyReader, Bytes, HttpAnswer, HttpRequest, HttpStream, Method, Outbound, OutboundError, Reason,
};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, registration_problems};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use ever_pinler_plugin_api::{Capability, HostRule, Version};
use ever_pinler_test_utils::test_clock;
use serde_json::{Value, json};

// guide: begin
/// The plugin: what it is, the account it asks for, and the one host it reaches.
struct FirstMail;

#[async_trait]
impl Plugin for FirstMail {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("example.first-mail"),
            "First Mail",
            "Sends the mails of a project with your own account.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn MailSender>()
        .credentials(CredentialsSchema::new(vec![CredentialField::secret(
            "apiKey", "API key",
        )]))
        .capability(Capability::Secrets(vec!["apiKey".into()]))
        .capability(Capability::Http(vec![HostRule::Named(
            "api.mail.example.com".into(),
        )]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn MailSender>(|host| Ok(Arc::new(Account(host))));
    }
}

/// The account of one workspace at the service.
struct Account(HostHandle);

#[async_trait]
impl MailSender for Account {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<SenderDescription> {
        Ok(description())
    }

    async fn domain(&self, _: &Call, _: DomainAsk) -> Answer<DomainState> {
        let records = Vec::new();
        Ok(DomainState {
            verified: true,
            records,
            note: None,
        })
    }

    async fn send(&self, _: &Call, mail: Outgoing) -> Answer<SentMail> {
        mail.check(&description())?;
        let url = "https://api.mail.example.com/v1/mails".parse();
        let url = url.map_err(|_| CallError::permanent("bad_address", "the address of the API"))?;
        let key = self.0.secret("apiKey")?.reveal();
        let request = HttpRequest::new(Method::Post, url)
            .header("authorization", format!("Bearer {key}"))
            .json(&json!(mail)); // This service takes a mail in our form. Most want one of their own.
        let answer = self.0.http()?.send(request).await?;
        if !answer.is_success() {
            return Err(refused(&answer));
        }
        let number = mail.message_id.as_str().to_owned();
        let service_id = ServiceId::new(number)
            .map_err(|_| CallError::outcome_unknown("the number is no id"))?;
        Ok(SentMail {
            service_id,
            message_id: mail.message_id,
        })
    }

    async fn find(&self, _: &Call, _: FindAsk) -> Answer<Found> {
        Ok(Found::CannotSay)
    }

    async fn read_callback(&self, _: &Call, _: RawRequest) -> Answer<CallbackRead> {
        Err(callback_refused("this service sends no requests"))
    }
}

/// What the service can do. What it cannot do is said here as well, so nobody asks for it.
fn description() -> SenderDescription {
    SenderDescription {
        streams: vec![Stream::Service, Stream::Bulk],
        reports: Vec::new(),
        callback: None,
        repeats: Repeats::NotSafe,
        look_up: LookUp::CannotSay,
        takes_mail_in: false,
        keeps_message_id: true,
        largest_mail: 10 * 1024 * 1024,
        most_a_second: Some(10),
        most_a_day: None,
        checks_domains: false,
    }
}

/// What an answer means for the sender. The log never repeats the words of the service.
fn refused(answer: &HttpAnswer) -> CallError {
    let log = format!("the service answered {}", answer.status);
    match answer.status {
        401 => failed(codes::LOGIN_REFUSED, log).person("Enter a new API key for First Mail."),
        // The service knows nothing at this place. That says nothing about the person who was to get the mail.
        404 => failed(codes::ACCOUNT_STOPPED, log)
            .person("First Mail does not know this account. Look there, then connect it again."),
        422 if is_about_the_address(answer) => failed(codes::RECIPIENT_REFUSED, log),
        422 => failed(codes::MESSAGE_REFUSED, log),
        429 => {
            let asked = answer.header("retry-after");
            let seconds = asked.and_then(|text| text.parse().ok()).unwrap_or(60);
            failed(codes::TOO_MANY_REQUESTS, log).wait(seconds)
        }
        _ => failed(codes::OUTCOME_UNKNOWN, log),
    }
}

/// Whether the service itself names the address as the reason, with a word of its own in the body.
fn is_about_the_address(answer: &HttpAnswer) -> bool {
    let body: Option<Value> = serde_json::from_str(&answer.text()).ok();
    body.is_some_and(|body| body["code"] == "address_refused")
}
// guide: end

const KEY: &str = "made-up-key-of-the-test";

/// The made-up server of the service.
#[derive(Default)]
struct Server {
    arrived: Mutex<Vec<Arrived>>,
    calls: Mutex<usize>,
    next: Mutex<Option<ServiceAnswer>>,
}

/// A body that comes in one piece.
struct OnePiece(Option<Vec<u8>>);

#[async_trait]
impl BodyReader for OnePiece {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(self.0.take())
    }
}

/// The status of a code, and the word in the body. Nothing for what this service never answers.
fn answer_of(code: &str) -> Option<(u16, &'static str)> {
    match code {
        codes::LOGIN_REFUSED => Some((401, "")),
        codes::ACCOUNT_STOPPED => Some((404, "")),
        codes::MESSAGE_REFUSED => Some((422, "text_refused")),
        codes::RECIPIENT_REFUSED => Some((422, "address_refused")),
        codes::TOO_MANY_REQUESTS => Some((429, "")),
        _ => None,
    }
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

/// The mail in the body of a request.
fn read(body: &[u8]) -> Arrived {
    let mail: Value = serde_json::from_slice(body).expect("a mail as JSON");
    let headers = mail["headers"].as_array().cloned().unwrap_or_default();
    let pairs = headers
        .iter()
        .map(|one| (text(&one["name"]), text(&one["value"])));
    Arrived {
        to: vec![text(&mail["to"])],
        subject: text(&mail["subject"]),
        text: text(&mail["text"]),
        html: mail["html"].as_str().map(ToOwned::to_owned),
        headers: pairs.collect(),
        message_id: text(&mail["message_id"]),
        stream: serde_json::from_value(mail["stream"].clone()).expect("a stream"),
    }
}

#[async_trait]
impl Outbound for Server {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let next = self.next.lock().expect("a free lock").take();
        if next == Some(ServiceAnswer::NotReached) {
            let log = "nobody listens at api.mail.example.com";
            return Err(OutboundError::new(Reason::ConnectionRefused, log));
        }
        *self.calls.lock().expect("a free lock") += 1;
        let mut answer = HttpStream {
            status: 202,
            url: request.url,
            headers: Vec::new(),
            body: Box::new(OnePiece(None)),
        };
        if let Some(ServiceAnswer::Code(code, pause)) = next {
            let (status, word) = answer_of(code).expect("an answer of the service");
            answer.status = status;
            let body = json!({ "code": word }).to_string();
            answer.body = Box::new(OnePiece(Some(body.into_bytes())));
            let header = pause.map(|seconds| ("retry-after".to_owned(), seconds.to_string()));
            answer.headers.extend(header);
            return Ok(answer);
        }
        let mail = read(&request.body.0);
        self.arrived.lock().expect("a free lock").push(mail);
        if next == Some(ServiceAnswer::LoseAnswer) {
            let log = "the connection to api.mail.example.com ended";
            return Err(OutboundError::new(Reason::ConnectionClosed, log));
        }
        Ok(answer)
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

struct FirstBench(Arc<Server>);

impl Bench for FirstBench {
    fn sender(&self) -> Arc<dyn MailSender> {
        let host = HostHandle::builder(FirstMail.manifest().id, Arc::new(test_clock()))
            .credentials([("apiKey", KEY)])
            .outbound(self.0.clone())
            .build();
        let mut registrar = Registrar::default();
        FirstMail.register(&mut registrar);
        let registration = registrar.into_registrations().remove(0);
        let built = (registration.factory)(host).expect("a sender");
        built.get::<dyn MailSender>().expect("the same contract")
    }

    fn manifest(&self) -> Manifest {
        FirstMail.manifest()
    }

    fn next(&self, answer: ServiceAnswer) -> bool {
        if let ServiceAnswer::Code(code, _) = answer
            && answer_of(code).is_none()
        {
            return false;
        }
        *self.0.next.lock().expect("a free lock") = Some(answer);
        true
    }

    fn arrived(&self) -> Vec<Arrived> {
        self.0.arrived.lock().expect("a free lock").clone()
    }

    fn calls(&self) -> usize {
        *self.0.calls.lock().expect("a free lock")
    }

    fn domain(&self) -> Option<DomainName> {
        None
    }

    fn request(&self, _: TellAbout<'_>) -> Option<RawRequest> {
        None
    }

    fn broken(&self, _: TellAbout<'_>, _: FaultyRequest) -> Option<RawRequest> {
        None
    }

    fn secrets(&self) -> Vec<String> {
        vec![KEY.to_owned()]
    }
}

#[tokio::test]
async fn the_first_plugin_keeps_every_rule() {
    conformance::sender(&FirstBench(Arc::default())).await;
}

#[test]
fn only_a_word_about_the_address_puts_it_on_the_list() {
    let answers = |status, body: &str| {
        refused(&HttpAnswer {
            status,
            url: "https://api.mail.example.com/v1/mails"
                .parse()
                .expect("a URL"),
            headers: Vec::new(),
            body: Bytes(body.as_bytes().to_vec()),
        })
    };
    let gone = answers(404, "");
    assert_eq!(gone.kind, Failure::Halt, "it stops the sender");
    assert!(gone.person.is_some(), "a person reads what to do");
    let about_the_address = r#"{ "code": "address_refused" }"#;
    let noted = answers(422, about_the_address);
    assert!(notes_the_address(&noted.code));
    let bodies = ["", "Not found", r#"{ "code": "text_refused" }"#];
    let of_every_status = (300..600).flat_map(|status| bodies.map(|body| answers(status, body)));
    let others = of_every_status.chain([answers(404, about_the_address)]);
    let noted: Vec<_> = others.filter(|one| notes_the_address(&one.code)).collect();
    assert_eq!(noted, []);
}

#[test]
fn its_manifest_is_sound_and_matches_what_is_registered() {
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    let problems = FirstMail.manifest().problems(&platform);
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(registration_problems(&FirstMail), Vec::<String>::new());
}

#[test]
fn the_guide_shows_this_plugin() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../docs/plugins.md");
    let guide = std::fs::read_to_string(file).expect("the guide");
    let here = include_str!("first_plugin.rs").replace("\r\n", "\n");
    let (_, from) = here.split_once("// guide: begin\n").expect("the begin");
    let (example, _) = from.split_once("// guide: end\n").expect("the end");
    assert!(
        guide.replace("\r\n", "\n").contains(example),
        "docs/plugins.md needs the plugin of this file:\n{example}"
    );
}
