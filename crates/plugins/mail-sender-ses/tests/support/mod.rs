// SPDX-License-Identifier: Apache-2.0
//! Amazon SES and its topic, played in memory.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_mail_sender_api::testing::{Bench as _, FaultyRequest, TellAbout, ToldKind};
use ever_pinler_mail_sender_api::{DomainName, RawRequest, RawValue, ReportKind, SentMail, Stream};
use ever_pinler_mail_service::testing::{
    Answers, Played, Said, Service, Taken, body_of, call, header, mail, read_whole,
};
use ever_pinler_plugin_api::outbound::{Bytes, HttpRequest, Method};
use ever_pinler_plugin_api::plugin::Plugin;
use ever_pinler_plugin_mail_sender_ses::{Ses, fields};
use ever_pinler_test_utils::TEST_NOW;
use ring::rand::SystemRandom;
use ring::signature::{RSA_PKCS1_SHA256, RsaKeyPair};
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

const ANSWERS: &str = include_str!("../../fixtures/answers.json");
const SIGNING_KEY: &str = include_str!("../../fixtures/signing-key.pem");
const KEY_ID: &str = "AKIDMADEUP";
pub(crate) const SECRET: &str = "made-up/secret+access-key";
const TOPIC: &str = "arn:aws:sns:eu-west-1:123456789012:reports";
/// The certificate the messages of the topic are signed with, and another one.
pub(crate) const CERTIFICATE: &str =
    "https://sns.eu-west-1.amazonaws.com/SimpleNotificationService-0a1b2c.pem";
const OTHER_CERTIFICATE: &str =
    "https://sns.eu-west-1.amazonaws.com/SimpleNotificationService-3d4e5f.pem";

/// What is the matter with the account.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    /// Nothing.
    Open,
    Sandbox,
    StandsStill,
    /// The key may send and read nothing.
    OnlySends,
    /// The key may read and not send.
    OnlyReads,
    /// The configuration set is not there.
    NoSet,
    /// The topic takes no yes.
    NoYes,
}

pub(crate) struct SesThere {
    answers: Answers,
    state: State,
}

pub(crate) fn there(state: State) -> Played<SesThere> {
    Played::new(SesThere {
        answers: Answers::from_file(ANSWERS),
        state,
    })
}

/// The account with some of its fields changed.
pub(crate) fn account_with(changed: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    let mut account = vec![
        (fields::REGION, "eu-west-1".to_owned()),
        (fields::KEY_ID, KEY_ID.to_owned()),
        (fields::SECRET, SECRET.to_owned()),
        (fields::CONFIGURATION_SET, "reports".to_owned()),
        (fields::TOPIC, TOPIC.to_owned()),
    ];
    for (name, value) in &mut account {
        let changed = changed.iter().find(|(other, _)| other == name);
        if let Some((_, other)) = changed {
            (*other).clone_into(value);
        }
    }
    account
}

/// Every call to SES is signed for this account, this day and this region.
fn assert_signed(request: &HttpRequest) {
    let signature = header(request, "authorization");
    let begin = format!(
        "AWS4-HMAC-SHA256 Credential={KEY_ID}/{}/eu-west-1/ses/aws4_request, SignedHeaders=",
        &header(request, "x-amz-date")[..8]
    );
    assert!(signature.starts_with(&begin), "{signature}");
    let names = if request.body.0.is_empty() {
        "host;x-amz-date"
    } else {
        "content-type;host;x-amz-date"
    };
    assert!(signature.contains(&format!("SignedHeaders={names}, Signature=")));
}

fn tag(body: &Value, name: &str) -> String {
    let tags = body["EmailTags"].as_array().expect("tags");
    let found = tags.iter().find(|one| one["Name"] == name);
    let value = found.and_then(|one| one["Value"].as_str());
    value.expect("a tag").to_owned()
}

impl Service for SesThere {
    fn plugin(&self) -> &dyn Plugin {
        &Ses
    }

    fn account(&self) -> Vec<(&'static str, String)> {
        account_with(&[])
    }

    fn answers(&self) -> &Answers {
        &self.answers
    }

    fn hands_over(&self, request: &HttpRequest) -> bool {
        self.refuses().is_none()
            && request.method == Method::Post
            && request.url.path() == "/v2/email/outbound-emails"
    }

    fn read(&self, request: &HttpRequest, number: usize) -> Taken {
        assert_signed(request);
        let body = body_of(request);
        let id = format!("m-{number}");
        let raw = body["Content"]["Raw"]["Data"].as_str().expect("the bytes");
        let mut mail = read_whole(&STANDARD.decode(raw).expect("base64"));
        let to = body["Destination"]["ToAddresses"].as_array();
        let text = |value: &Value| value.as_str().expect("a text").to_owned();
        mail.to = to.expect("a list").iter().map(text).collect();
        mail.message_id = format!("<{id}@eu-west-1.amazonses.com>");
        if tag(&body, "pinler-stream") == "bulk" {
            mail.stream = Stream::Bulk;
        }
        Taken {
            key: tag(&body, "pinler-key"),
            mail,
            id,
        }
    }

    fn refusal(&self, code: &str) -> Option<&'static str> {
        match code {
            "too_many_requests" => Some("too-many"),
            "message_refused" => Some("not-valid"),
            "recipient_refused" => Some("wrong-address"),
            "login_refused" => Some("wrong-key"),
            "account_stopped" => Some("paused"),
            "domain_not_verified" => Some("not-proven"),
            "outcome_unknown" => Some("server-error"),
            _ => None,
        }
    }

    fn other(&self, request: &HttpRequest, _: &[Taken]) -> Said {
        if request.url.host_str() == Some("sns.eu-west-1.amazonaws.com") {
            return self.topic_says(request);
        }
        assert_signed(request);
        if request.method == Method::Post
            && let Some(name) = self.refuses()
        {
            return self.answers.give(name, &[]);
        }
        assert_eq!(request.method, Method::Get, "nothing else is changed there");
        let name = match (request.url.path(), self.state) {
            (_, State::OnlySends) => "only-sends",
            ("/v2/email/account", State::Sandbox) => "account-in-the-sandbox",
            ("/v2/email/account", State::StandsStill) => "account-that-stands-still",
            ("/v2/email/account", _) => "account",
            ("/v2/email/identities/news.example.com", _) => "domain",
            ("/v2/email/identities/own.example.com", _) => "domain-with-its-own-key",
            _ => "no-such-domain",
        };
        self.answers.give(name, &[])
    }

    fn asks_for_pauses(&self) -> bool {
        false
    }

    fn domain(&self) -> Option<DomainName> {
        DomainName::parse("news.example.com").ok()
    }

    fn request(&self, about: TellAbout<'_>, taken: &Taken) -> Option<RawRequest> {
        let (id, key) = (taken.id.as_str(), taken.key.as_str());
        let message = match about.kind {
            ToldKind::Report(kind) => event_as(kind, id, key, about.at),
            ToldKind::Opened => event("Open", id, Some(key), about.at),
            ToldKind::Unknown => event("Rendering Failure", id, Some(key), about.at),
            ToldKind::MailIn => return None,
            // What has another form than a message of a topic has no proof either.
            ToldKind::Unreadable => {
                let mut request = Topical::notice("{}").signed();
                request.body = Bytes(b"{ this is".to_vec());
                return Some(request);
            }
        };
        let topical = Topical {
            at: about.at,
            ..Topical::notice(message.to_string())
        };
        Some(topical.signed())
    }

    fn broken(
        &self,
        mut request: RawRequest,
        fault: FaultyRequest,
        _: OffsetDateTime,
    ) -> Option<RawRequest> {
        let mut body: Value = serde_json::from_slice(&request.body.0).expect("a body in JSON");
        match fault {
            FaultyRequest::ChangedByte => {
                let message = body["Message"].as_str().expect("a message");
                body["Message"] = json!(message.replacen("2026", "2025", 1));
            }
            FaultyRequest::MissingHeader => {
                body.as_object_mut().expect("fields").remove("Signature");
            }
            FaultyRequest::OtherSecret => body["SigningCertURL"] = json!(OTHER_CERTIFICATE),
        }
        request.body = Bytes(body.to_string().into_bytes());
        Some(request)
    }

    fn secrets(&self) -> Vec<String> {
        vec![SECRET.to_owned(), KEY_ID.to_owned()]
    }
}

impl SesThere {
    /// The answer to every mail, for an account that sends none.
    fn refuses(&self) -> Option<&'static str> {
        match self.state {
            State::Sandbox => Some("sandbox"),
            State::OnlyReads => Some("only-sends"),
            State::NoSet => Some("no-such-set"),
            _ => None,
        }
    }

    fn topic_says(&self, request: &HttpRequest) -> Said {
        assert_eq!(request.method, Method::Get);
        assert_eq!(request.headers.len(), 0, "nothing of the account goes here");
        let certificate = |text: &str| self.answers.give("certificate", &[("certificate", text)]);
        match request.url.as_str() {
            CERTIFICATE => certificate(include_str!("../../fixtures/certificate.pem")),
            OTHER_CERTIFICATE => certificate(include_str!("../../fixtures/other-certificate.pem")),
            address if address.contains("Action=ConfirmSubscription") => {
                let name = if self.state == State::NoYes {
                    "nothing-here"
                } else {
                    "confirmed"
                };
                self.answers.give(name, &[])
            }
            _ => self.answers.give("nothing-here", &[]),
        }
    }
}

/// A message of a topic, before it is signed.
pub(crate) struct Topical {
    pub(crate) kind: &'static str,
    pub(crate) topic: &'static str,
    pub(crate) message: String,
    pub(crate) token: Option<&'static str>,
    pub(crate) version: &'static str,
    pub(crate) certificate: String,
    pub(crate) at: OffsetDateTime,
}

impl Topical {
    pub(crate) fn notice(message: impl Into<String>) -> Self {
        Self {
            kind: "Notification",
            topic: TOPIC,
            message: message.into(),
            token: None,
            version: "2",
            certificate: CERTIFICATE.to_owned(),
            at: TEST_NOW,
        }
    }

    /// The request as SNS makes it. Its id follows from the message, so a repeated one has the same.
    pub(crate) fn signed(&self) -> RawRequest {
        let id = format!("message-{}", self.message.len());
        let time = written(self.at);
        let elsewhere = "https://example.com/?Action=ConfirmSubscription";
        let mut fields = vec![
            ("Message", self.message.as_str()),
            ("MessageId", id.as_str()),
        ];
        fields.extend(self.token.map(|_| ("SubscribeURL", elsewhere)));
        fields.push(("Timestamp", time.as_str()));
        fields.extend(self.token.map(|token| ("Token", token)));
        fields.extend([("TopicArn", self.topic), ("Type", self.kind)]);
        let lines = fields
            .iter()
            .map(|(name, value)| format!("{name}\n{value}\n"));
        let text: String = lines.collect();
        let mut body = json!({
            "SignatureVersion": self.version,
            "Signature": signature(&text),
            "SigningCertURL": self.certificate,
            "UnsubscribeURL": "https://example.com/?Action=Unsubscribe",
        });
        for (name, value) in fields {
            body[name] = json!(value);
        }
        let header = |(name, value): (&str, &str)| RawValue {
            name: name.to_owned(),
            value: value.to_owned(),
        };
        let headers = [
            ("x-amz-sns-message-type", self.kind),
            ("x-amz-sns-topic-arn", self.topic),
        ];
        RawRequest {
            headers: headers.map(header).to_vec(),
            query: Vec::new(),
            body: Bytes(body.to_string().into_bytes()),
        }
    }
}

fn signature(text: &str) -> String {
    let (_, rest) = SIGNING_KEY
        .split_once("-----BEGIN PRIVATE KEY-----")
        .expect("a key");
    let (packed, _) = rest.split_once("-----END PRIVATE KEY-----").expect("a key");
    let packed: String = packed.split_whitespace().collect();
    let key = STANDARD.decode(packed).expect("base64");
    let key = RsaKeyPair::from_pkcs8(&key).expect("a key of the tests");
    let mut signature = vec![0; key.public().modulus_len()];
    let chance = SystemRandom::new();
    key.sign(&RSA_PKCS1_SHA256, &chance, text.as_bytes(), &mut signature)
        .expect("a signature");
    STANDARD.encode(signature)
}

fn written(time: OffsetDateTime) -> String {
    time.format(&Rfc3339).expect("a time")
}

/// An event with the parts every one has.
pub(crate) fn event(kind: &str, id: &str, key: Option<&str>, at: OffsetDateTime) -> Value {
    let mut event = json!({
        "eventType": kind,
        "mail": {
            "timestamp": written(at),
            "source": "somebody",
            "messageId": id,
            "destination": ["somebody"],
            "tags": { "ses:configuration-set": ["reports"] },
        },
    });
    if let Some(key) = key {
        event["mail"]["tags"]["pinler-key"] = json!([key]);
    }
    event
}

/// The event behind a report.
pub(crate) fn event_as(kind: ReportKind, id: &str, key: &str, at: OffsetDateTime) -> Value {
    let time = written(at);
    let with = |name: &str, part: &str, what: Value| {
        let mut event = event(name, id, Some(key), at);
        event[part] = what;
        event
    };
    let bounce = |kind: &str| {
        let person = json!({
            "emailAddress": "somebody",
            "action": "failed",
            "status": "5.1.1",
            "diagnosticCode": "smtp; 550 5.1.1 somebody is not known here",
        });
        let bounce = json!({
            "bounceType": kind,
            "bounceSubType": "General",
            "bouncedRecipients": [person],
            "feedbackId": "feedback-1",
            "timestamp": time,
        });
        with("Bounce", "bounce", bounce)
    };
    match kind {
        ReportKind::Delivered => with("Delivery", "delivery", json!({ "timestamp": time })),
        ReportKind::Delayed => {
            let delay = json!({ "timestamp": time, "delayType": "MailboxFull" });
            with("DeliveryDelay", "deliveryDelay", delay)
        }
        ReportKind::BouncedForGood => bounce("Permanent"),
        ReportKind::BouncedForNow => bounce("Transient"),
        ReportKind::Complained => {
            let complaint = json!({
                "feedbackId": "feedback-2",
                "complaintFeedbackType": "abuse",
                "timestamp": time,
            });
            with("Complaint", "complaint", complaint)
        }
        ReportKind::Unsubscribed | ReportKind::Clicked => panic!("SES sends no {kind:?}"),
    }
}

/// A mail the service took, and the bench that has it.
pub(crate) async fn with_one_mail() -> (Played<SesThere>, SentMail) {
    let played = there(State::Open);
    let sent = played.sender().send(&call(), mail("k-1")).await;
    (played, sent.expect("a mail it takes"))
}
