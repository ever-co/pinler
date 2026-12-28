// SPDX-License-Identifier: Apache-2.0
//! The reports of Mailgun (<https://documentation.mailgun.com/docs/mailgun/user-manual/webhooks/webhooks>).
//!
//! Mailgun signs the time and a random token with HMAC-SHA256
//! (<https://documentation.mailgun.com/docs/mailgun/user-manual/webhooks/securing-webhooks>) and **not** what stands beside
//! them. So who holds one request could send it again with another report in it. That is why the token goes to the sender
//! as a mark that counts once, and a second request with it counts for nothing.
//!
//! A request without a yes comes again for about 8 hours
//! (<https://documentation.mailgun.com/docs/mailgun/user-manual/webhooks/webhook-retries>). The id of a report is unique
//! within one day only, so the day stands before it.

use ever_pinler_core::contract::Answer;
use ever_pinler_mail_sender_api::failure::callback_refused;
use ever_pinler_mail_sender_api::proof::{is_fresh, is_same};
use ever_pinler_mail_sender_api::{
    About, CallbackRead, RawRequest, Report, ReportId, ReportKind, SendKey, ServiceId,
};
use ever_pinler_mail_service::{Entry, filled, hmac_sha256, read_of, reason_number};
use ever_pinler_plugin_api::host::HostHandle;
use serde::Deserialize;
use serde_json::{Number, Value};
use time::OffsetDateTime;

use crate::fields;
use crate::wire::KEY_NAME;

/// How old a request may be: 8 hours of repeats, and an hour because clocks differ.
pub const WINDOW_MINUTES: u32 = 9 * 60;

/// The reports it sends.
pub const REPORTS: [ReportKind; 6] = [
    ReportKind::Delivered,
    ReportKind::Delayed,
    ReportKind::BouncedForGood,
    ReportKind::BouncedForNow,
    ReportKind::Complained,
    ReportKind::Unsubscribed,
];

/// What it tells beside the reports about a mail.
const NO_REPORTS: [&str; 4] = ["accepted", "opened", "clicked", "stored"];

const SECONDS_OF_A_DAY: i64 = 24 * 60 * 60;

#[derive(Debug, Deserialize)]
struct Body {
    signature: Signature,
    #[serde(rename = "event-data")]
    event: Event,
}

#[derive(Debug, Deserialize)]
struct Signature {
    timestamp: String,
    token: String,
    #[serde(rename = "signature")]
    sum: String,
}

/// What happened, with the fields the reports need.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Event {
    #[serde(rename = "event", default)]
    name: String,
    #[serde(default)]
    id: String,
    /// Seconds since 1970, with a fraction.
    timestamp: Option<Number>,
    #[serde(default)]
    severity: String,
    #[serde(default)]
    reason: String,
    #[serde(default)]
    delivery_status: Value,
    /// Our values. A mail without any has an empty list here.
    #[serde(default)]
    user_variables: Value,
    #[serde(default)]
    message: Value,
}

/// The key requests are signed with. None without one.
pub(crate) fn signing_key(host: &HostHandle) -> Option<&str> {
    filled(host, fields::SIGNING_KEY)
}

/// Proves a request, then reads it.
pub(crate) fn read(host: &HostHandle, request: &RawRequest) -> Answer<CallbackRead> {
    request.fits(false)?;
    let key = signing_key(host).ok_or_else(|| callback_refused("signature"))?;
    let body: Body =
        serde_json::from_slice(&request.body.0).map_err(|_| callback_refused("body"))?;
    body.signature.prove(key, host.now())?;
    let token = ReportId::new(body.signature.token);
    let token = token.map_err(|_| callback_refused("signature"))?;
    Ok(CallbackRead {
        counts_once: Some(token),
        ..read_of([body.event.entry()])
    })
}

impl Signature {
    /// Checks the signature, then the time.
    fn prove(&self, key: &str, now: OffsetDateTime) -> Answer<()> {
        let refused = || callback_refused("signature");
        let signed = [self.timestamp.as_bytes(), self.token.as_bytes()];
        let wanted = hmac_sha256(key.as_bytes(), &signed).ok_or_else(refused)?;
        if self.token.is_empty() || !is_same(self.sum.as_bytes(), hex(&wanted).as_bytes()) {
            return Err(refused());
        }
        let seconds = self.timestamp.parse().ok();
        let signed_at = seconds.and_then(moment);
        let signed_at = signed_at.ok_or_else(|| callback_refused("time"))?;
        is_fresh(signed_at, now, WINDOW_MINUTES)
    }
}

/// The sum as Mailgun writes it.
fn hex(sum: &[u8]) -> String {
    const SIGNS: &[u8; 16] = b"0123456789abcdef";
    let signs = sum.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    signs
        .map(|half| char::from(SIGNS[usize::from(half)]))
        .collect()
}

fn moment(seconds: i64) -> Option<OffsetDateTime> {
    OffsetDateTime::from_unix_timestamp(seconds).ok()
}

impl Event {
    fn entry(&self) -> Entry {
        if NO_REPORTS.contains(&self.name.as_str()) {
            return Entry::NoReport;
        }
        Entry::from(self.report())
    }

    /// The report. None for a kind nobody here knows, and for one without the parts every report has.
    fn report(&self) -> Option<Report> {
        let kind = self.kind()?;
        let is_bounce = [ReportKind::BouncedForGood, ReportKind::BouncedForNow].contains(&kind);
        let at = self.at()?;
        Some(Report {
            id: self.report_id(at)?,
            about: self.about()?,
            kind,
            // A mail that Mailgun still tries is told of as one that waits, so a bounce is always the end.
            is_final: true,
            code: self.code().filter(|_| is_bounce),
            at,
        })
    }

    fn kind(&self) -> Option<ReportKind> {
        match self.name.as_str() {
            "delivered" => Some(ReportKind::Delivered),
            "failed" if self.severity == "temporary" => Some(ReportKind::Delayed),
            "failed" => Some(self.kind_of_failure()),
            "complained" => Some(ReportKind::Complained),
            "unsubscribed" => Some(ReportKind::Unsubscribed),
            _ => None,
        }
    }

    /// Mailgun tries no more. Only what it says of the address is one for good: a hard bounce, or an address it keeps back
    /// because of an earlier one. A mail that got too old or that a server did not want says nothing about the next one.
    fn kind_of_failure(&self) -> ReportKind {
        match self.reason.as_str() {
            "suppress-bounce" | "suppress-complaint" => ReportKind::BouncedForGood,
            "suppress-unsubscribe" => ReportKind::Unsubscribed,
            "bounce" if self.is_hard() => ReportKind::BouncedForGood,
            _ => ReportKind::BouncedForNow,
        }
    }

    /// Whether a bounce is one for good. An older form of the report does not say so, and then the reason alone counts.
    fn is_hard(&self) -> bool {
        let kind = self.delivery_status.get("bounce-type");
        kind.and_then(Value::as_str)
            .is_none_or(|kind| kind == "hard")
    }

    fn code(&self) -> Option<String> {
        let words = ["enhanced-code", "message", "description"];
        let mut words = words
            .iter()
            .filter_map(|name| self.delivery_status.get(name));
        words.find_map(|value| reason_number(value.as_str()?))
    }

    /// The whole seconds. The fraction is no part of anything a person reads.
    fn at(&self) -> Option<OffsetDateTime> {
        let seconds = self.timestamp.as_ref()?.to_string();
        let whole = seconds.split('.').next()?;
        moment(whole.parse().ok()?)
    }

    fn report_id(&self, at: OffsetDateTime) -> Option<ReportId> {
        if self.id.is_empty() {
            return None;
        }
        let day = at.unix_timestamp().div_euclid(SECONDS_OF_A_DAY);
        ReportId::new(format!("{day}-{}", self.id)).ok()
    }

    /// The mail by our key, or by its id at Mailgun for one that was sent from elsewhere.
    fn about(&self) -> Option<About> {
        let key = self.user_variables.get(KEY_NAME).and_then(Value::as_str);
        if let Some(key) = key.and_then(|key| SendKey::parse(key).ok()) {
            return Some(About::Key(key));
        }
        let id = self.message.pointer("/headers/message-id")?.as_str()?;
        let id = ServiceId::new(id.trim_matches(['<', '>']));
        id.ok().map(About::ServiceId)
    }
}
