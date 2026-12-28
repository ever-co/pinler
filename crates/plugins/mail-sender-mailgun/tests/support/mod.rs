// SPDX-License-Identifier: Apache-2.0
//! Mailgun, played in memory. Its requests are signed with a made-up key.

use std::collections::BTreeMap;

use ever_pinler_mail_sender_api::testing::{
    Arrived, Bench as _, FaultyRequest, TellAbout, ToldKind,
};
use ever_pinler_mail_sender_api::{DomainName, RawRequest, ReportKind, SentMail, Stream};
use ever_pinler_mail_service::hmac_sha256;
use ever_pinler_mail_service::testing::{
    Answers, Played, Said, Service, Taken, call, header, mail,
};
use ever_pinler_plugin_api::outbound::{Bytes, HttpRequest, Method};
use ever_pinler_plugin_api::plugin::Plugin;
use ever_pinler_plugin_mail_sender_mailgun::{Mailgun, fields};
use ever_pinler_test_utils::TEST_NOW;
use serde_json::{Value, json};
use time::OffsetDateTime;
use url::form_urlencoded;

const ANSWERS: &str = include_str!("../../fixtures/answers.json");
pub(crate) const KEY: &str = "made-up-api-key";
pub(crate) const SIGNING_KEY: &str = "made-up-signing-key";
/// `api:made-up-api-key` in base64.
const SIGN_IN: &str = "Basic YXBpOm1hZGUtdXAtYXBpLWtleQ==";
pub(crate) const DOMAIN: &str = "news.example.com";

/// What a key may do, or how the domain of the account stands.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Account {
    /// It may do everything, and the domain is in this state.
    With(&'static str),
    /// The same with an active domain, and Mailgun writes a line of its own under every mail.
    AddsALine,
    /// It sends and may not look at the domain.
    OnlySends,
    WrongKey,
    NoDomain,
}

pub(crate) struct MailgunThere {
    answers: Answers,
    account: Account,
}

pub(crate) fn there(account: Account) -> Played<MailgunThere> {
    let answers = Answers::from_file(ANSWERS);
    Played::new(MailgunThere { answers, account })
}

/// The values of a call, by their names. A name that stands there twice would hide a second recipient.
pub(crate) fn form_of(request: &HttpRequest) -> BTreeMap<String, String> {
    let mut form = BTreeMap::new();
    for (name, value) in form_urlencoded::parse(&request.body.0) {
        let before = form.insert(name.clone().into_owned(), value.into_owned());
        assert_eq!(before, None, "{name} twice");
    }
    form
}

/// The sum over the time and the token, as Mailgun writes it.
fn signature(key: &str, time: &str, token: &str) -> String {
    let sum = hmac_sha256(key.as_bytes(), &[time.as_bytes(), token.as_bytes()]);
    let bytes = sum.expect("a sum");
    let digits: Vec<String> = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    digits.concat()
}

/// A request with this event and this token, signed with this key.
pub(crate) fn signed(key: &str, token: &str, event: &Value, at: OffsetDateTime) -> RawRequest {
    let time = at.unix_timestamp().to_string();
    let signature = signature(key, &time, token);
    let body = json!({
        "signature": { "timestamp": time, "token": token, "signature": signature },
        "event-data": event,
    });
    RawRequest {
        headers: Vec::new(),
        query: Vec::new(),
        body: Bytes(body.to_string().into_bytes()),
    }
}

/// The same request with its body changed.
fn changed(mut request: RawRequest, change: impl Fn(&mut Value)) -> RawRequest {
    let mut body: Value = serde_json::from_slice(&request.body.0).expect("a body in JSON");
    change(&mut body);
    request.body = Bytes(body.to_string().into_bytes());
    request
}

impl Service for MailgunThere {
    fn plugin(&self) -> &dyn Plugin {
        &Mailgun
    }

    fn account(&self) -> Vec<(&'static str, String)> {
        vec![
            (fields::API_KEY, KEY.to_owned()),
            (fields::DOMAIN, DOMAIN.to_owned()),
            (fields::SIGNING_KEY, SIGNING_KEY.to_owned()),
        ]
    }

    fn answers(&self) -> &Answers {
        &self.answers
    }

    fn hands_over(&self, request: &HttpRequest) -> bool {
        request.method == Method::Post && !request.body.0.is_empty()
    }

    fn read(&self, request: &HttpRequest, number: usize) -> Taken {
        assert_eq!(header(request, "authorization"), SIGN_IN);
        assert_eq!(request.url.path(), "/v3/news.example.com/messages");
        let form = form_of(request);
        let value = |name: &str| form.get(name).cloned();
        let has = |name: &str| value(name).unwrap_or_else(|| panic!("no {name}"));
        let own = form.iter().filter_map(|(name, value)| {
            let name = name.strip_prefix("h:")?;
            Some((name.to_owned(), value.clone()))
        });
        Taken {
            id: format!("m-{number}@{DOMAIN}"),
            key: has("v:pinler-key"),
            mail: Arrived {
                to: vec![has("to")],
                subject: has("subject"),
                text: has("text"),
                html: value("html"),
                headers: own.collect(),
                message_id: has("h:Message-Id"),
                stream: if has("v:pinler-stream") == "bulk" {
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
            "account_stopped" => Some("stopped"),
            "domain_not_verified" => Some("not-there"),
            "outcome_unknown" => Some("server-error"),
            _ => None,
        }
    }

    fn other(&self, request: &HttpRequest, _: &[Taken]) -> Said {
        assert_eq!(header(request, "authorization"), SIGN_IN);
        if request.method == Method::Post {
            return self.answers.give(self.to_an_empty_mail(), &[]);
        }
        if request.url.path() == format!("/v3/domains/{DOMAIN}/tracking") {
            let line = match self.account {
                Account::AddsALine => "adds-a-line",
                Account::With("unverified") => "server-error",
                _ => "adds-nothing",
            };
            return self.answers.give(line, &[]);
        }
        let name = request.url.path().strip_prefix("/v4/domains/");
        let name = name.expect("nobody asks for anything else");
        match self.account {
            Account::WrongKey | Account::OnlySends => self.answers.give("wrong-key", &[]),
            Account::With(state) => self.standing(name, state),
            Account::AddsALine => self.standing(name, "active"),
            Account::NoDomain => self.answers.give("not-there", &[]),
        }
    }

    fn asks_for_pauses(&self) -> bool {
        false
    }

    fn domain(&self) -> Option<DomainName> {
        DomainName::parse(DOMAIN).ok()
    }

    fn request(&self, about: TellAbout<'_>, taken: &Taken) -> Option<RawRequest> {
        let named = |event| event_of(event, &taken.id, Some(&taken.key), about.at);
        let event = match about.kind {
            ToldKind::Report(kind) => event_as(kind, &taken.id, Some(&taken.key), about.at),
            ToldKind::Opened => named("opened"),
            ToldKind::Unknown => named("something-new"),
            ToldKind::MailIn => return None,
            ToldKind::Unreadable => json!("no event"),
        };
        // Mailgun makes the token by chance. Here it follows from what is told, so a repeated request has the same.
        let mark = format!("token-{:?}", about.kind);
        Some(signed(SIGNING_KEY, &mark, &event, about.at))
    }

    /// The signature covers the time and the token, so these are what is changed. See the tests for the rest of the body.
    fn broken(
        &self,
        request: RawRequest,
        fault: FaultyRequest,
        _: OffsetDateTime,
    ) -> Option<RawRequest> {
        Some(match fault {
            FaultyRequest::ChangedByte => changed(request, |body| {
                body["signature"]["token"] = json!("another");
            }),
            FaultyRequest::MissingHeader => changed(request, |body| {
                body["signature"] = json!({ "token": "alone" });
            }),
            FaultyRequest::OtherSecret => changed(request, |body| {
                let part =
                    |name: &str| body["signature"][name].as_str().expect("a text").to_owned();
                let other = signature("another-key", &part("timestamp"), &part("token"));
                body["signature"]["signature"] = json!(other);
            }),
        })
    }

    fn secrets(&self) -> Vec<String> {
        vec![KEY.to_owned(), SIGNING_KEY.to_owned()]
    }
}

impl MailgunThere {
    fn standing(&self, name: &str, state: &str) -> Said {
        if name != DOMAIN {
            return self.answers.give("not-there", &[]);
        }
        let values = [("name", name), ("state", state)];
        self.answers.give("domain", &values)
    }

    fn to_an_empty_mail(&self) -> &'static str {
        match self.account {
            Account::WrongKey => "wrong-key",
            Account::NoDomain => "not-there",
            Account::With(_) | Account::AddsALine | Account::OnlySends => "not-valid",
        }
    }
}

/// An event with the fields every one has. Its id follows from what it tells, so a repeated one has the same.
pub(crate) fn event_of(kind: &str, id: &str, key: Option<&str>, at: OffsetDateTime) -> Value {
    let mut event = json!({
        "event": kind,
        "id": format!("{kind}-{id}"),
        "timestamp": 0,
        "log-level": "info",
        "recipient": "somebody",
        "message": { "headers": { "message-id": id, "from": "somebody", "subject": "News" } },
        "user-variables": [],
    });
    // Mailgun writes the time with a fraction.
    let seconds = format!("{}.372891", at.unix_timestamp());
    event["timestamp"] = serde_json::from_str(&seconds).expect("a number");
    if let Some(key) = key {
        event["user-variables"] = json!({ "pinler-key": key, "pinler-stream": "service" });
    }
    event
}

/// A mail that did not arrive.
pub(crate) fn failed(severity: &str, reason: &str, status: Value) -> Value {
    let id = format!("m-1@{DOMAIN}");
    let mut event = event_of("failed", &id, Some("k-1"), TEST_NOW);
    event["severity"] = json!(severity);
    event["reason"] = json!(reason);
    event["delivery-status"] = status;
    event
}

/// The event behind a report.
pub(crate) fn event_as(kind: ReportKind, id: &str, key: Option<&str>, at: OffsetDateTime) -> Value {
    let named = |event| event_of(event, id, key, at);
    let failure = |severity: &str, reason: &str| {
        let mut event = named("failed");
        event["id"] = json!(format!("{severity}-{reason}-{id}"));
        event["severity"] = json!(severity);
        event["reason"] = json!(reason);
        event["delivery-status"] = json!({
            "attempt-no": 1,
            "code": 550,
            "enhanced-code": "5.1.1",
            "message": "550 5.1.1 somebody is not known here",
        });
        event
    };
    match kind {
        ReportKind::Delivered => named("delivered"),
        ReportKind::Delayed => failure("temporary", "generic"),
        ReportKind::BouncedForGood => failure("permanent", "bounce"),
        ReportKind::BouncedForNow => failure("permanent", "old"),
        ReportKind::Complained => named("complained"),
        ReportKind::Unsubscribed => named("unsubscribed"),
        ReportKind::Clicked => panic!("Mailgun is told to count no links"),
    }
}

/// A mail the service took, and the bench that has it.
pub(crate) async fn with_one_mail() -> (Played<MailgunThere>, SentMail) {
    let played = there(Account::With("active"));
    let sent = played.sender().send(&call(), mail("k-1")).await;
    (played, sent.expect("a mail it takes"))
}
