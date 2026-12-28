// SPDX-License-Identifier: Apache-2.0
//! The reports of Amazon SES, which it publishes to a topic
//! (<https://docs.aws.amazon.com/ses/latest/dg/event-publishing-retrieving-sns-contents.html>).
//!
//! A configuration set publishes events, and they bring the tags of the mail. A domain can publish notices of its own to
//! the same topic: those have no tags and name the mail by its id. Both have the same parts.

use ever_pinler_core::contract::Answer;
use ever_pinler_mail_sender_api::failure::callback_refused;
use ever_pinler_mail_sender_api::{
    About, CallbackRead, RawRequest, Report, ReportId, ReportKind, SendKey, ServiceId,
};
use ever_pinler_mail_service::{Entry, read_of, reason_number};
use ever_pinler_plugin_api::host::HostHandle;
use serde::Deserialize;
use serde_json::Value;
use time::OffsetDateTime;

use crate::account;
use crate::certificates::Certificates;
use crate::topic;
use crate::wire::KEY_TAG;

/// The reports it sends.
pub const REPORTS: [ReportKind; 5] = [
    ReportKind::Delivered,
    ReportKind::Delayed,
    ReportKind::BouncedForGood,
    ReportKind::BouncedForNow,
    ReportKind::Complained,
];

/// What it publishes beside the reports, and the notice that a topic was connected.
const NO_REPORTS: [&str; 6] = [
    "Send",
    "Open",
    "Click",
    "Rendering Failure",
    "Subscription",
    "AmazonSnsSubscriptionSucceeded",
];

/// What happened, with the mail it happened to.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Event {
    #[serde(rename = "eventType", alias = "notificationType")]
    kind: String,
    #[serde(default)]
    mail: Mail,
    bounce: Option<Bounce>,
    complaint: Option<Complaint>,
    delivery: Option<Happened>,
    delivery_delay: Option<Happened>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Mail {
    message_id: String,
    tags: Value,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Bounce {
    #[serde(rename = "bounceType")]
    kind: String,
    feedback_id: String,
    #[serde(default)]
    bounced_recipients: Vec<Bounced>,
    #[serde(with = "time::serde::rfc3339")]
    timestamp: OffsetDateTime,
}

/// What the server of the person said. Their address stands beside it and is not read.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Bounced {
    status: String,
    diagnostic_code: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Complaint {
    feedback_id: String,
    #[serde(rename = "complaintFeedbackType", default)]
    kind: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    timestamp: OffsetDateTime,
}

#[derive(Debug, Deserialize)]
struct Happened {
    #[serde(with = "time::serde::rfc3339")]
    timestamp: OffsetDateTime,
}

/// The parts of a report that differ between the kinds.
struct Told {
    kind: ReportKind,
    /// The id of the report at SES. None: the one of its message stands in.
    id: Option<String>,
    code: Option<String>,
    at: OffsetDateTime,
}

impl Told {
    const fn new(kind: ReportKind, at: OffsetDateTime) -> Self {
        Self {
            kind,
            id: None,
            code: None,
            at,
        }
    }
}

/// Proves a request, then reads it. A topic that asks whether it may send gets its yes.
pub(crate) async fn read(
    host: &HostHandle,
    known: &Certificates,
    request: &RawRequest,
) -> Answer<CallbackRead> {
    let topic = account::topic(host).ok().flatten();
    let topic = topic.ok_or_else(|| callback_refused("topic"))?;
    let (message, sent_at) = topic::prove(host, known, &topic, request).await?;
    let entry = match message.kind.as_str() {
        "Notification" => entry(&message, sent_at),
        "SubscriptionConfirmation" => {
            topic::confirm(host, &topic, &message).await?;
            Entry::NoReport
        }
        _ => Entry::NoReport,
    };
    Ok(read_of([entry]))
}

/// What a message says. When a topic is connected SES writes a plain sentence to it, and that is no report.
fn entry(message: &topic::Message, sent_at: OffsetDateTime) -> Entry {
    let body: Value = serde_json::from_str(&message.content).unwrap_or_default();
    if !body.is_object() {
        return Entry::NoReport;
    }
    let Ok(event) = serde_json::from_value::<Event>(body) else {
        return Entry::LeftOut;
    };
    if event.is_no_report() {
        return Entry::NoReport;
    }
    Entry::from(event.report(&message.id, sent_at))
}

fn happened(kind: ReportKind, part: Option<&Happened>) -> Option<Told> {
    part.map(|part| Told::new(kind, part.timestamp))
}

impl Event {
    /// An open, a link, a mail that was only taken, or a person who said that a mail is no spam.
    fn is_no_report(&self) -> bool {
        let is_praise = self.complaint.as_ref().is_some_and(Complaint::is_praise);
        NO_REPORTS.contains(&self.kind.as_str()) || is_praise
    }

    /// The report. None for a kind nobody here knows, and for one without the parts every report has.
    fn report(&self, message_id: &str, sent_at: OffsetDateTime) -> Option<Report> {
        let told = self.told(sent_at)?;
        Some(Report {
            id: ReportId::new(told.id.as_deref().unwrap_or(message_id)).ok()?,
            about: self.mail.about()?,
            kind: told.kind,
            // SES tells of a bounce when it has given up.
            is_final: true,
            code: told.code,
            at: told.at,
        })
    }

    fn told(&self, sent_at: OffsetDateTime) -> Option<Told> {
        match self.kind.as_str() {
            "Delivery" => happened(ReportKind::Delivered, self.delivery.as_ref()),
            "DeliveryDelay" => happened(ReportKind::Delayed, self.delivery_delay.as_ref()),
            "Bounce" => self.bounce.as_ref().map(Bounce::told),
            "Complaint" => self.complaint.as_ref().map(Complaint::told),
            // SES took the mail and found a virus in it. That says nothing about the address.
            "Reject" => Some(Told::new(ReportKind::BouncedForNow, sent_at)),
            _ => None,
        }
    }
}

impl Bounce {
    /// Only "Permanent" is one for good, also for an address on the account's own list of those that bounced before.
    /// "Transient" and "Undetermined" say nothing about the address.
    fn told(&self) -> Told {
        let is_for_good = self.kind == "Permanent";
        let kind = if is_for_good {
            ReportKind::BouncedForGood
        } else {
            ReportKind::BouncedForNow
        };
        let words = self.bounced_recipients.iter();
        let mut words = words.flat_map(|one| [&one.status, &one.diagnostic_code]);
        Told {
            kind,
            id: Some(self.feedback_id.clone()),
            code: words.find_map(|text| reason_number(text)),
            at: self.timestamp,
        }
    }
}

impl Complaint {
    fn is_praise(&self) -> bool {
        self.kind.as_deref() == Some("not-spam")
    }

    fn told(&self) -> Told {
        Told {
            id: Some(self.feedback_id.clone()),
            ..Told::new(ReportKind::Complained, self.timestamp)
        }
    }
}

impl Mail {
    /// The mail by our key, or by its id at SES for one that was sent from elsewhere.
    fn about(&self) -> Option<About> {
        let key = self.tags.get(KEY_TAG).and_then(|values| values.get(0));
        if let Some(key) = key.and_then(Value::as_str) {
            return SendKey::parse(key).ok().map(About::Key);
        }
        ServiceId::new(self.message_id.as_str())
            .ok()
            .map(About::ServiceId)
    }
}
