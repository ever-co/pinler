// SPDX-License-Identifier: Apache-2.0
//! The reports of Resend (<https://resend.com/docs/dashboard/webhooks/introduction>).
//!
//! Resend sends them through Svix, whose page says how a request is proven
//! (<https://docs.svix.com/receiving/verifying-payloads/how-manual>): HMAC-SHA256 over the id, the time and the body as it
//! came, joined with dots. The header holds one signature for each secret that is in use, so a new secret can take the
//! place of an old one without a gap. A repeated request keeps its id, and the id is signed, so it is the id of the report.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::contract::Answer;
use ever_pinler_mail_sender_api::failure::callback_refused;
use ever_pinler_mail_sender_api::proof::{is_fresh, is_same};
use ever_pinler_mail_sender_api::{
    About, CallbackRead, RawRequest, Report, ReportId, ReportKind, SendKey, ServiceId,
};
use ever_pinler_mail_service::{Entry, filled, hmac_sha256, read_of, reason_number};
use ever_pinler_plugin_api::host::HostHandle;
use serde::Deserialize;
use serde_json::Value;
use time::OffsetDateTime;

use crate::fields;
use crate::wire::KEY_TAG;

/// How old a request may be. Svix signs each attempt anew with its own time.
pub const WINDOW_MINUTES: u32 = 5;

/// The reports it sends.
pub const REPORTS: [ReportKind; 5] = [
    ReportKind::Delivered,
    ReportKind::Delayed,
    ReportKind::BouncedForGood,
    ReportKind::BouncedForNow,
    ReportKind::Complained,
];

/// What it tells of a mail beside the reports.
const NO_REPORTS: [&str; 5] = [
    "email.sent",
    "email.scheduled",
    "email.opened",
    "email.clicked",
    "email.received",
];

#[derive(Debug, Deserialize)]
struct Body {
    #[serde(rename = "type")]
    kind: String,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(default)]
    data: Data,
}

/// The mail it is about.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Data {
    email_id: Option<String>,
    tags: Value,
    bounce: Option<Bounce>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Bounce {
    #[serde(rename = "type")]
    kind: String,
    message: String,
    #[serde(rename = "diagnosticCode")]
    server_said: Option<Vec<String>>,
}

/// The secret requests are signed with. None without one, or for a text that is none.
pub(crate) fn signing_secret(host: &HostHandle) -> Option<Vec<u8>> {
    let packed = filled(host, fields::SIGNING_SECRET)?.strip_prefix("whsec_")?;
    let secret = STANDARD.decode(packed).ok()?;
    (!secret.is_empty()).then_some(secret)
}

/// Proves a request, then reads it.
pub(crate) fn read(host: &HostHandle, request: &RawRequest) -> Answer<CallbackRead> {
    request.fits(false)?;
    let secret = signing_secret(host).ok_or_else(|| callback_refused("signature"))?;
    let id = prove(&secret, request, host.now())?;
    let body: Body =
        serde_json::from_slice(&request.body.0).map_err(|_| callback_refused("body"))?;
    Ok(read_of([body.entry(id)]))
}

/// Checks the signature, then the time. Gives back the id of the request.
fn prove<'a>(secret: &[u8], request: &'a RawRequest, now: OffsetDateTime) -> Answer<&'a str> {
    let refused = || callback_refused("signature");
    let id = request.header("svix-id")?;
    let time = request.header("svix-timestamp")?;
    let brought = request.header("svix-signature")?;
    let signed = [id.as_bytes(), b".", time.as_bytes(), b".", &request.body.0];
    let wanted = hmac_sha256(secret, &signed).ok_or_else(refused)?;
    let first_kind = brought.split(' ').filter_map(|one| one.strip_prefix("v1,"));
    let mut signatures = first_kind.filter_map(|packed| STANDARD.decode(packed).ok());
    if !signatures.any(|one| is_same(&one, &wanted)) {
        return Err(refused());
    }
    let seconds: i64 = time.parse().map_err(|_| callback_refused("time"))?;
    let signed_at =
        OffsetDateTime::from_unix_timestamp(seconds).map_err(|_| callback_refused("time"))?;
    is_fresh(signed_at, now, WINDOW_MINUTES)?;
    Ok(id)
}

impl Body {
    /// What does not begin like this tells of a contact or a domain, and of no mail.
    fn entry(&self, id: &str) -> Entry {
        let kind = self.kind.as_str();
        if !kind.starts_with("email.") || NO_REPORTS.contains(&kind) {
            return Entry::NoReport;
        }
        Entry::from(self.report(id))
    }

    fn kind_of_report(&self) -> Option<ReportKind> {
        match self.kind.as_str() {
            "email.delivered" => Some(ReportKind::Delivered),
            "email.delivery_delayed" => Some(ReportKind::Delayed),
            "email.complained" => Some(ReportKind::Complained),
            "email.bounced" => Some(self.kind_of_bounce()),
            // Resend took the mail and kept it back, because this address bounced or complained before.
            "email.suppressed" => Some(ReportKind::BouncedForGood),
            // Resend took the mail and then could not send it. That says nothing about the address.
            "email.failed" => Some(ReportKind::BouncedForNow),
            _ => None,
        }
    }

    /// Only "Permanent" is one for good. "Transient" and "Undetermined" say nothing about the address.
    fn kind_of_bounce(&self) -> ReportKind {
        let is_for_good = self.data.bounce.as_ref();
        if is_for_good.is_some_and(|bounce| bounce.kind == "Permanent") {
            return ReportKind::BouncedForGood;
        }
        ReportKind::BouncedForNow
    }

    /// The report. None for a kind nobody here knows, and for one without the parts every report has.
    fn report(&self, id: &str) -> Option<Report> {
        Some(Report {
            id: ReportId::new(id).ok()?,
            about: self.about()?,
            kind: self.kind_of_report()?,
            // Resend tells of a bounce when it has given up.
            is_final: true,
            code: self.reason(),
            at: self.created_at,
        })
    }

    fn reason(&self) -> Option<String> {
        let bounce = self.data.bounce.as_ref()?;
        let server_said = bounce.server_said.iter().flatten();
        let mut words = server_said.chain([&bounce.message]);
        words.find_map(|text| reason_number(text))
    }

    /// The mail by our key, or by its id at Resend for one that was sent from elsewhere.
    fn about(&self) -> Option<About> {
        let key = self.data.tags.get(KEY_TAG).and_then(Value::as_str);
        if let Some(key) = key.and_then(|text| SendKey::parse(text).ok()) {
            return Some(About::Key(key));
        }
        let id = ServiceId::new(self.data.email_id.as_deref()?).ok()?;
        Some(About::ServiceId(id))
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_mail_sender_api::RawValue;
    use ever_pinler_plugin_api::outbound::Bytes;
    use time::Duration;

    use super::*;

    /// The example of Svix's own page, so our sum is the one it makes.
    #[test]
    fn the_signature_is_the_one_of_the_public_example() {
        let secret = STANDARD
            .decode("plJ3nmyCDGBKInavdOK15jsl")
            .expect("a secret");
        let header = |name: &str, value: &str| RawValue {
            name: name.to_owned(),
            value: value.to_owned(),
        };
        let signature = "v1,rAvfW3dJ/X/qxhsaXPOyyCGmRKsaKWcsNccKXlIktD0=";
        let request = |signature: &str| RawRequest {
            headers: vec![
                header("svix-id", "msg_loFOjxBNrRLzqYUf"),
                header("svix-timestamp", "1731705121"),
                header("svix-signature", signature),
            ],
            query: Vec::new(),
            body: Bytes(br#"{"event_type":"ping","data":{"success":true}}"#.to_vec()),
        };
        let then = OffsetDateTime::from_unix_timestamp(1_731_705_121).expect("a time");
        let good = request(signature);
        let id = prove(&secret, &good, then);
        assert_eq!(id, Ok("msg_loFOjxBNrRLzqYUf"));
        let two = format!("v1,AAAA v1a,BBBB {signature}");
        assert!(
            prove(&secret, &request(&two), then).is_ok(),
            "a second secret"
        );
        let other_kind = signature.replace("v1,", "v1a,");
        assert!(prove(&secret, &request(&other_kind), then).is_err());
        assert!(prove(b"another", &request(signature), then).is_err());
        let late = then + Duration::minutes(5) + Duration::SECOND;
        let old = prove(&secret, &request(signature), late).expect_err("too old");
        assert_eq!(old.log, "time");
    }
}
