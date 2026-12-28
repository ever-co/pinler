// SPDX-License-Identifier: Apache-2.0
//! SendGrid, played in memory. Its requests are signed with keys that are made for each run.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_mail_sender_api::testing::{
    Arrived, Bench as _, FaultyRequest, TellAbout, ToldKind,
};
use ever_pinler_mail_sender_api::{DomainName, RawRequest, RawValue, ReportKind, SentMail, Stream};
use ever_pinler_mail_service::testing::{
    Answers, Played, Said, Service, Taken, body_of, call, header, mail,
};
use ever_pinler_plugin_api::outbound::{Bytes, HttpRequest, Method};
use ever_pinler_plugin_api::plugin::Plugin;
use ever_pinler_plugin_mail_sender_sendgrid::{SendGrid, fields};
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair as _};
use serde_json::{Value, json};
use time::OffsetDateTime;

const ANSWERS: &str = include_str!("../../fixtures/answers.json");
pub(crate) const KEY: &str = "SG.made-up-api-key";
const SIGNATURE: &str = "x-twilio-email-event-webhook-signature";
const TIME: &str = "x-twilio-email-event-webhook-timestamp";

/// What stands before the point of a key on the curve P-256, in the form a public key is written (RFC 5480).
const BEFORE_THE_POINT: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];

/// What a key may do.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Key {
    Everything,
    /// It sends and may not look at the domains.
    OnlySends,
    /// It may not send.
    OnlyReads,
    /// Everything, in an account without a domain.
    NoDomains,
    /// It is let in nowhere, not even to its own rights.
    LetInNowhere,
}

pub(crate) struct SendGridThere {
    answers: Answers,
    key: Key,
    signs: EcdsaKeyPair,
    another: EcdsaKeyPair,
}

fn new_key() -> EcdsaKeyPair {
    let (kind, chance) = (&ECDSA_P256_SHA256_ASN1_SIGNING, SystemRandom::new());
    let made = EcdsaKeyPair::generate_pkcs8(kind, &chance).expect("a new key");
    EcdsaKeyPair::from_pkcs8(kind, made.as_ref(), &chance).expect("a key")
}

pub(crate) fn there(key: Key) -> Played<SendGridThere> {
    Played::new(SendGridThere::new(key))
}

fn text(value: &Value, name: &str) -> String {
    value[name].as_str().unwrap_or_default().to_owned()
}

fn content(body: &Value, kind: &str) -> Option<String> {
    let parts = body["content"].as_array().expect("the parts");
    let part = parts.iter().find(|one| one["type"] == kind)?;
    Some(text(part, "value"))
}

impl SendGridThere {
    pub(crate) fn new(key: Key) -> Self {
        Self {
            answers: Answers::from_file(ANSWERS),
            key,
            signs: new_key(),
            another: new_key(),
        }
    }

    /// The verification key as its page shows it.
    pub(crate) fn shown_key(&self) -> String {
        let point = self.signs.public_key().as_ref();
        STANDARD.encode([&BEFORE_THE_POINT[..], point].concat())
    }

    /// A request with this list, as SendGrid makes it.
    pub(crate) fn tells(&self, events: &Value, at: OffsetDateTime) -> RawRequest {
        // The body ends with a line break, and that is signed too.
        signed(format!("{events}\r\n").into_bytes(), &self.signs, at)
    }
}

fn signed(body: Vec<u8>, key: &EcdsaKeyPair, time: OffsetDateTime) -> RawRequest {
    let seconds = time.unix_timestamp().to_string();
    let whole = [seconds.as_bytes(), &body].concat();
    let signature = key.sign(&SystemRandom::new(), &whole).expect("a signature");
    let headers = [
        (SIGNATURE, STANDARD.encode(signature.as_ref())),
        (TIME, seconds),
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

impl Service for SendGridThere {
    fn plugin(&self) -> &dyn Plugin {
        &SendGrid
    }

    fn account(&self) -> Vec<(&'static str, String)> {
        vec![
            (fields::API_KEY, KEY.to_owned()),
            (fields::VERIFICATION_KEY, self.shown_key()),
        ]
    }

    fn answers(&self) -> &Answers {
        &self.answers
    }

    fn hands_over(&self, request: &HttpRequest) -> bool {
        self.key != Key::OnlyReads
            && request.method == Method::Post
            && request.url.path() == "/v3/mail/send"
    }

    fn read(&self, request: &HttpRequest, number: usize) -> Taken {
        assert_eq!(header(request, "authorization"), format!("Bearer {KEY}"));
        let body = body_of(request);
        let person = |one: &Value| text(one, "email");
        let to = body["personalizations"][0]["to"].as_array();
        let headers = body["headers"].as_object().expect("headers");
        let value = |value: &Value| value.as_str().expect("a text").to_owned();
        let headers = headers
            .iter()
            .map(|(name, held)| (name.clone(), value(held)));
        let is_bulk = body["custom_args"]["pinler-stream"] == "bulk";
        Taken {
            id: format!("m-{number}"),
            key: text(&body["custom_args"], "pinler-key"),
            mail: Arrived {
                to: to.expect("a list").iter().map(person).collect(),
                subject: text(&body, "subject"),
                text: content(&body, "text/plain").expect("a text"),
                html: content(&body, "text/html"),
                headers: headers.collect(),
                message_id: text(&body["headers"], "Message-ID"),
                stream: if is_bulk {
                    Stream::Bulk
                } else {
                    Stream::Service
                },
            },
        }
    }

    fn refusal(&self, code: &str) -> Option<&'static str> {
        match code {
            "too_many_requests" => Some("too-many"),
            "message_refused" => Some("not-valid"),
            "recipient_refused" => Some("wrong-address"),
            "login_refused" => Some("wrong-key"),
            "account_stopped" => Some("disabled"),
            "domain_not_verified" => Some("not-proven"),
            "out_of_credit" => Some("plan-used"),
            "outcome_unknown" => Some("server-error"),
            _ => None,
        }
    }

    fn other(&self, request: &HttpRequest, _: &[Taken]) -> Said {
        assert_eq!(header(request, "authorization"), format!("Bearer {KEY}"));
        if request.method == Method::Post {
            return self.answers.give("no-right", &[]);
        }
        let name = match (request.url.path(), self.key) {
            (_, Key::LetInNowhere) | ("/v3/whitelabel/domains", Key::OnlySends) => "no-right",
            ("/v3/scopes", Key::OnlyReads) => "rights-without-mail",
            ("/v3/scopes", _) => "rights",
            ("/v3/whitelabel/domains", Key::NoDomains) => "no-domains",
            ("/v3/whitelabel/domains", _) => "domains",
            (path, _) => panic!("nobody asks for {path}"),
        };
        self.answers.give(name, &[])
    }

    fn asks_for_pauses(&self) -> bool {
        false
    }

    /// One that has some of its records and not all.
    fn domain(&self) -> Option<DomainName> {
        DomainName::parse("old.news.example.com").ok()
    }

    fn request(&self, about: TellAbout<'_>, taken: &Taken) -> Option<RawRequest> {
        let named = |event| event_of(event, &taken.id, Some(&taken.key), about.at);
        let event = match about.kind {
            ToldKind::Report(kind) => event_as(kind, taken, about.at),
            ToldKind::Opened => named("open"),
            ToldKind::Unknown => named("something_new"),
            ToldKind::MailIn => return None,
            ToldKind::Unreadable => {
                return Some(signed(b"{ this is".to_vec(), &self.signs, about.at));
            }
        };
        Some(self.tells(&json!([event]), about.at))
    }

    fn broken(
        &self,
        mut request: RawRequest,
        fault: FaultyRequest,
        time: OffsetDateTime,
    ) -> Option<RawRequest> {
        match fault {
            FaultyRequest::ChangedByte => request.body.0[2] ^= 1,
            FaultyRequest::MissingHeader => request.headers.retain(|one| one.name != TIME),
            FaultyRequest::OtherSecret => {
                return Some(signed(request.body.0, &self.another, time));
            }
        }
        Some(request)
    }

    fn secrets(&self) -> Vec<String> {
        vec![KEY.to_owned()]
    }
}

/// An event with the fields every one has. Its id follows from what it tells, so a repeated one has the same.
pub(crate) fn event_of(kind: &str, id: &str, key: Option<&str>, at: OffsetDateTime) -> Value {
    let mut event = json!({
        "email": "somebody",
        "event": kind,
        "timestamp": at.unix_timestamp(),
        "smtp-id": format!("<{id}@mail.example.net>"),
        "sg_event_id": format!("{kind}-{id}"),
        "sg_message_id": format!("{id}.filter-1.2.3"),
    });
    if let Some(key) = key {
        event["pinler-key"] = json!(key);
    }
    event
}

/// The event behind a report.
pub(crate) fn event_as(kind: ReportKind, taken: &Taken, at: OffsetDateTime) -> Value {
    let named = |event| event_of(event, &taken.id, Some(&taken.key), at);
    let bounce = |kind: &str| {
        let mut event = named("bounce");
        event["type"] = json!(kind);
        event["status"] = json!("5.1.1");
        event["reason"] = json!("550 5.1.1 somebody is not known here");
        event["bounce_classification"] = json!("Invalid Address");
        event
    };
    match kind {
        ReportKind::Delivered => named("delivered"),
        ReportKind::Delayed => named("deferred"),
        ReportKind::BouncedForGood => bounce("bounce"),
        ReportKind::BouncedForNow => bounce("blocked"),
        ReportKind::Complained => named("spamreport"),
        ReportKind::Unsubscribed => named("unsubscribe"),
        ReportKind::Clicked => panic!("SendGrid is told to count no links"),
    }
}

/// A mail the service took, and the bench that has it.
pub(crate) async fn with_one_mail() -> (Played<SendGridThere>, SentMail) {
    let played = there(Key::Everything);
    let sent = played.sender().send(&call(), mail("k-1")).await;
    (played, sent.expect("a mail it takes"))
}
