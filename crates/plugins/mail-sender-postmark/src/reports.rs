// SPDX-License-Identifier: Apache-2.0
//! The reports of Postmark (<https://postmarkapp.com/developer/webhooks/webhooks-overview>).
//!
//! Postmark signs nothing. It sends the user name and the password that stand in the address a person gave it, and each
//! request tells one thing. It repeats a request that was not answered with 200, so the id of a report is made from what
//! it tells and is the same each time.

use ever_pinler_core::contract::Answer;
use ever_pinler_core::secret::Secret;
use ever_pinler_mail_sender_api::failure::callback_refused;
use ever_pinler_mail_sender_api::{
    About, CallbackRead, RawRequest, Report, ReportId, ReportKind, SendKey, ServiceId,
};
use ever_pinler_mail_service::{Entry, filled, read_of, reason_number};
use ever_pinler_plugin_api::host::HostHandle;
use serde::Deserialize;
use serde_json::{Map, Value};
use time::OffsetDateTime;

use crate::fields;
use crate::wire::KEY_NAME;

/// The reports it sends.
pub const REPORTS: [ReportKind; 6] = [
    ReportKind::Delivered,
    ReportKind::Delayed,
    ReportKind::BouncedForGood,
    ReportKind::BouncedForNow,
    ReportKind::Complained,
    ReportKind::Unsubscribed,
];

/// One request. Which of its times is filled depends on what it tells.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Body {
    record_type: String,
    #[serde(rename = "MessageID", default)]
    message_id: Option<String>,
    #[serde(default)]
    metadata: Option<Map<String, Value>>,
    /// The number of a bounce or a complaint.
    #[serde(rename = "ID", default)]
    id: Option<u64>,
    /// The kind of a bounce.
    #[serde(rename = "Type", default)]
    kind: Option<String>,
    #[serde(default)]
    details: Option<String>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    delivered_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    bounced_at: Option<OffsetDateTime>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    changed_at: Option<OffsetDateTime>,
    /// Who left a list: the person, the customer or Postmark.
    #[serde(default)]
    origin: Option<String>,
    #[serde(default)]
    suppress_sending: bool,
    #[serde(default)]
    suppression_reason: Option<String>,
}

/// The user name and the password a request has to bring, when the account has both.
pub(crate) fn proof(host: &HostHandle) -> Option<(&str, Secret)> {
    let user = filled(host, fields::REPORT_USER)?;
    let password = filled(host, fields::REPORT_PASSWORD)?;
    Some((user, Secret::new(password)))
}

/// Proves a request, then reads it.
pub(crate) fn read(host: &HostHandle, request: &RawRequest) -> Answer<CallbackRead> {
    request.fits(false)?;
    let (user, password) = proof(host).ok_or_else(|| callback_refused("password"))?;
    request.brings_password(user, &password)?;
    let body: Body =
        serde_json::from_slice(&request.body.0).map_err(|_| callback_refused("body"))?;
    Ok(read_of([body.entry()]))
}

/// The kinds of <https://postmarkapp.com/developer/api/bounce-api> that say nothing about whether a mail arrived: an
/// automatic answer, a wish, or something of the account itself.
const NO_BOUNCES: [&str; 8] = [
    "AddressChange",
    "AutoResponder",
    "InboundError",
    "ManuallyDeactivated",
    "OpenRelayTest",
    "Subscribe",
    "TemplateRenderingFailed",
    "Unconfirmed",
];

/// What one request says, before it is a report.
struct ToldOf {
    kind: ReportKind,
    at: Option<OffsetDateTime>,
    /// What tells it from the other reports about the same mail.
    word: &'static str,
}

impl Body {
    fn entry(&self) -> Entry {
        if self.is_no_report() {
            return Entry::NoReport;
        }
        Entry::from(self.report())
    }

    /// An open, a link, a mail that only answers, or a change of a list that is told of elsewhere.
    fn is_no_report(&self) -> bool {
        let kind = self.kind.as_deref().unwrap_or_default();
        match self.record_type.as_str() {
            "Open" | "Click" => true,
            "Bounce" => NO_BOUNCES.contains(&kind),
            "SubscriptionChange" => !self.is_the_person_leaving(),
            _ => false,
        }
    }

    /// What it tells. None for a kind nobody here knows.
    fn told(&self) -> Option<ToldOf> {
        let told = |kind, at, word| Some(ToldOf { kind, at, word });
        match self.record_type.as_str() {
            "Delivery" => told(ReportKind::Delivered, self.delivered_at, "delivered"),
            "Bounce" => told(self.kind_of_bounce()?, self.bounced_at, "bounce"),
            "SpamComplaint" => told(ReportKind::Complained, self.bounced_at, "complaint"),
            "SubscriptionChange" => told(ReportKind::Unsubscribed, self.changed_at, "unsubscribed"),
            _ => None,
        }
    }

    /// The same request also comes after a bounce and a complaint, which have reports of their own, and after the customer
    /// changed the list. Only a person who left is told on.
    fn is_the_person_leaving(&self) -> bool {
        let is_by_hand = self.suppression_reason.as_deref() == Some("ManualSuppression");
        let is_the_person = self.origin.as_deref() == Some("Recipient");
        self.suppress_sending && is_by_hand && is_the_person
    }

    /// The other kinds of the same page. Only an address that does not exist is one for
    /// good: a mail that was kept out for its content or by a rule says nothing about the address.
    fn kind_of_bounce(&self) -> Option<ReportKind> {
        match self.kind.as_deref()? {
            "HardBounce" | "BadEmailAddress" => Some(ReportKind::BouncedForGood),
            "Transient" => Some(ReportKind::Delayed),
            "SpamComplaint" => Some(ReportKind::Complained),
            "Unsubscribe" => Some(ReportKind::Unsubscribed),
            "SoftBounce"
            | "DnsError"
            | "Blocked"
            | "SpamNotification"
            | "VirusNotification"
            | "ChallengeVerification"
            | "DMARCPolicy"
            | "SMTPApiError"
            | "Unknown" => Some(ReportKind::BouncedForNow),
            _ => None,
        }
    }

    /// The report. None for one without the parts every report has.
    fn report(&self) -> Option<Report> {
        let told = self.told()?;
        let mail = self.message_id.as_deref();
        let one = self.id.map(|number| number.to_string());
        let one = one.as_deref().or(mail)?;
        let id = ReportId::new(format!("{}:{one}", told.word)).ok()?;
        let reason = self.details.as_deref().and_then(reason_number);
        let is_bounce = [ReportKind::BouncedForGood, ReportKind::BouncedForNow];
        Some(Report {
            id,
            about: self.about()?,
            kind: told.kind,
            // Postmark tells of a bounce when it has given up.
            is_final: true,
            code: reason.filter(|_| is_bounce.contains(&told.kind)),
            at: told.at?,
        })
    }

    /// The mail by our key, or by its id at Postmark for one that was sent from elsewhere.
    fn about(&self) -> Option<About> {
        let metadata = self.metadata.as_ref();
        let key = metadata.and_then(|all| all.get(KEY_NAME)?.as_str());
        if let Some(key) = key.and_then(|text| SendKey::parse(text).ok()) {
            return Some(About::Key(key));
        }
        let id = ServiceId::new(self.message_id.as_deref()?).ok()?;
        Some(About::ServiceId(id))
    }
}
