// SPDX-License-Identifier: Apache-2.0
//! The reports of SendGrid (<https://www.twilio.com/docs/sendgrid/for-developers/tracking-events/event>).
//!
//! SendGrid gathers them and sends a list. It signs the time and the body as it came, with ECDSA over SHA-256
//! (<https://www.twilio.com/docs/sendgrid/for-developers/tracking-events/getting-started-event-webhook-security-features>),
//! and repeats a request that got no yes for 24 hours. Each report has an id of its own, and a repeated one keeps it.
//!
//! One report that cannot be used is counted and does not stop the others of its list: a refused list would come again for a
//! day and then be lost with everything in it.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::contract::Answer;
use ever_pinler_mail_sender_api::failure::callback_refused;
use ever_pinler_mail_sender_api::proof::is_fresh;
use ever_pinler_mail_sender_api::{
    About, CallbackRead, RawRequest, Report, ReportId, ReportKind, SendKey, ServiceId,
};
use ever_pinler_mail_service::{Entry, filled, read_of, reason_number};
use ever_pinler_plugin_api::host::HostHandle;
use rustls_pki_types::SubjectPublicKeyInfoDer;
use serde::Deserialize;
use serde_json::{Map, Value};
use time::OffsetDateTime;
use webpki::RawPublicKeyEntity;
use webpki::ring::ECDSA_P256_SHA256;

use crate::fields;
use crate::wire::KEY_NAME;

/// How old a request may be: a day of repeats, and an hour because clocks differ.
pub const WINDOW_MINUTES: u32 = 25 * 60;

/// The reports it sends.
pub const REPORTS: [ReportKind; 6] = [
    ReportKind::Delivered,
    ReportKind::Delayed,
    ReportKind::BouncedForGood,
    ReportKind::BouncedForNow,
    ReportKind::Complained,
    ReportKind::Unsubscribed,
];

const SIGNATURE: &str = "x-twilio-email-event-webhook-signature";
const TIME: &str = "x-twilio-email-event-webhook-timestamp";

/// What it tells beside the reports about a mail.
const NO_REPORTS: [&str; 5] = [
    "processed",
    "open",
    "click",
    "group_resubscribe",
    "account_status_change",
];

/// One entry of the list. Our own values stand among its fields.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
struct Event(Map<String, Value>);

/// The public key requests are checked with. None without one, or for a text that is none.
pub(crate) fn verification_key(host: &HostHandle) -> Option<Vec<u8>> {
    let typed = filled(host, fields::VERIFICATION_KEY)?;
    let key = STANDARD.decode(typed).ok()?;
    let is_one = RawPublicKeyEntity::try_from(&SubjectPublicKeyInfoDer::from(&*key)).is_ok();
    is_one.then_some(key)
}

/// Proves a request, then reads it.
pub(crate) fn read(host: &HostHandle, request: &RawRequest) -> Answer<CallbackRead> {
    request.fits(false)?;
    let key = verification_key(host).ok_or_else(|| callback_refused("signature"))?;
    prove(&key, request, host.now())?;
    let events: Vec<Event> =
        serde_json::from_slice(&request.body.0).map_err(|_| callback_refused("body"))?;
    // The page says that a report can come twice, also in one list. Then it counts once.
    Ok(read_of(events.iter().map(Event::entry)))
}

/// Checks the signature, then the time.
fn prove(key: &[u8], request: &RawRequest, now: OffsetDateTime) -> Answer<()> {
    let refused = || callback_refused("signature");
    let time = request.header(TIME)?;
    let signature = request.header(SIGNATURE)?;
    let signature = STANDARD.decode(signature).map_err(|_| refused())?;
    let key = SubjectPublicKeyInfoDer::from(key);
    let key = RawPublicKeyEntity::try_from(&key).map_err(|_| refused())?;
    let signed = [time.as_bytes(), &request.body.0].concat();
    let checked = key.verify_signature(ECDSA_P256_SHA256, &signed, &signature);
    checked.map_err(|_| refused())?;
    let signed_at = moment(time).ok_or_else(|| callback_refused("time"))?;
    is_fresh(signed_at, now, WINDOW_MINUTES)
}

/// A time as SendGrid writes it: the seconds since 1970.
fn moment(seconds: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::from_unix_timestamp(seconds.parse().ok()?).ok()
}

impl Event {
    fn text(&self, name: &str) -> &str {
        let value = self.0.get(name).and_then(Value::as_str);
        value.unwrap_or_default()
    }

    fn entry(&self) -> Entry {
        if NO_REPORTS.contains(&self.text("event")) {
            return Entry::NoReport;
        }
        Entry::from(self.report())
    }

    /// The report. None for a kind nobody here knows, and for one without the parts every report has.
    fn report(&self) -> Option<Report> {
        let kind = self.kind()?;
        let is_bounce = [ReportKind::BouncedForGood, ReportKind::BouncedForNow].contains(&kind);
        Some(Report {
            id: ReportId::new(self.text("sg_event_id")).ok()?,
            about: self.about()?,
            kind,
            // A mail that SendGrid still tries is told of as one that waits, so a bounce is always the end.
            is_final: true,
            code: self.reason().filter(|_| is_bounce),
            at: self.at()?,
        })
    }

    fn kind(&self) -> Option<ReportKind> {
        match self.text("event") {
            "delivered" => Some(ReportKind::Delivered),
            "deferred" => Some(ReportKind::Delayed),
            // The other type is "blocked": the server did not take this mail, and may take the next one.
            "bounce" if self.text("type") == "bounce" => Some(ReportKind::BouncedForGood),
            "bounce" => Some(ReportKind::BouncedForNow),
            "dropped" => Some(self.kind_of_drop()),
            "spamreport" => Some(ReportKind::Complained),
            "unsubscribe" | "group_unsubscribe" => Some(ReportKind::Unsubscribed),
            _ => None,
        }
    }

    /// SendGrid took the mail and kept it back. Only what it says of the address is one for good.
    fn kind_of_drop(&self) -> ReportKind {
        match self.text("reason") {
            "Bounced Address" | "Spam Reporting Address" | "Invalid" => ReportKind::BouncedForGood,
            "Unsubscribed Address" | "Group Unsubscribe" => ReportKind::Unsubscribed,
            _ => ReportKind::BouncedForNow,
        }
    }

    fn reason(&self) -> Option<String> {
        let words = ["status", "reason"].map(|name| self.text(name));
        words.into_iter().find_map(reason_number)
    }

    /// The pages show the time as a number and call it a text.
    fn at(&self) -> Option<OffsetDateTime> {
        match self.0.get("timestamp")? {
            Value::Number(seconds) => moment(&seconds.to_string()),
            Value::String(seconds) => moment(seconds),
            _ => None,
        }
    }

    /// The mail by our key, or by its id at SendGrid for one that was sent from elsewhere. The id the plugin was answered
    /// is the beginning of the one that stands here, up to the first dot.
    fn about(&self) -> Option<About> {
        if let Ok(key) = SendKey::parse(self.text(KEY_NAME)) {
            return Some(About::Key(key));
        }
        let id = self.text("sg_message_id").split('.').next()?;
        ServiceId::new(id).ok().map(About::ServiceId)
    }
}
