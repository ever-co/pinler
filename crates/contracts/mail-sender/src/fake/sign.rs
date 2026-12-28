// SPDX-License-Identifier: Apache-2.0
//! How the fake service proves its requests: the HMAC-SHA256 of `<seconds>.<body>`, as hex.

use std::fmt::Write as _;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::contract::Answer;
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::outbound::Bytes;
use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::Sha256;
use time::OffsetDateTime;

use crate::callback::{RawRequest, RawValue};
use crate::describe::CallbackProof;
use crate::failure::callback_refused;
use crate::proof::is_fresh;

/// The header with the time of a request, in seconds since 1970.
pub const TIME_HEADER: &str = "x-fake-time";
/// The header with the signature.
pub const SIGNATURE_HEADER: &str = "x-fake-signature";
/// The name beside the password, where the fake sends one.
pub const USER: &str = "pinler";

/// Proves the requests of the fake, and checks them, in one of the two ways a service does it.
#[derive(Debug, Clone)]
pub struct Signer {
    /// The way.
    pub proof: CallbackProof,
    /// The key or the password.
    pub secret: Secret,
}

impl Signer {
    /// A request with this body, proven at `at`.
    #[must_use]
    pub fn request(&self, body: &[u8], at: OffsetDateTime) -> RawRequest {
        let headers = match self.proof {
            CallbackProof::Signed { .. } => self.signed_headers(body, at),
            CallbackProof::SharedSecret => self.password_header(),
        };
        RawRequest {
            headers,
            query: Vec::new(),
            body: Bytes(body.to_vec()),
        }
    }

    /// Whether a request is proven and fresh, or the refusal of the step that failed.
    pub fn check(&self, request: &RawRequest, now: OffsetDateTime) -> Answer<()> {
        let CallbackProof::Signed { window_minutes } = self.proof else {
            return request.brings_password(USER, &self.secret);
        };
        let time = request.header(TIME_HEADER)?;
        let signature = request.header(SIGNATURE_HEADER)?;
        let mut bytes = Vec::new();
        for place in (0..signature.len()).step_by(2) {
            let pair = signature.get(place..place + 2).unwrap_or_default();
            let byte = u8::from_str_radix(pair, 16).map_err(|_| callback_refused("proof"))?;
            bytes.push(byte);
        }
        let mac = self.mac(time, &request.body.0);
        let is_proven = mac.is_some_and(|mac| mac.verify_slice(&bytes).is_ok());
        if !is_proven {
            return Err(callback_refused("proof"));
        }
        let seconds: i64 = time.parse().map_err(|_| callback_refused("time"))?;
        let signed_at = OffsetDateTime::from_unix_timestamp(seconds);
        let signed_at = signed_at.map_err(|_| callback_refused("time"))?;
        is_fresh(signed_at, now, window_minutes)
    }

    fn mac(&self, time: &str, body: &[u8]) -> Option<Hmac<Sha256>> {
        let mut mac = Hmac::<Sha256>::new_from_slice(self.secret.reveal().as_bytes()).ok()?;
        mac.update(time.as_bytes());
        mac.update(b".");
        mac.update(body);
        Some(mac)
    }

    fn signed_headers(&self, body: &[u8], at: OffsetDateTime) -> Vec<RawValue> {
        let time = at.unix_timestamp().to_string();
        let mac = self.mac(&time, body);
        let bytes = mac.map(|mac| mac.finalize().into_bytes().to_vec());
        let digits = hex(&bytes.unwrap_or_default());
        vec![header(TIME_HEADER, time), header(SIGNATURE_HEADER, digits)]
    }

    fn password_header(&self) -> Vec<RawValue> {
        let packed = STANDARD.encode(format!("{USER}:{}", self.secret.reveal()));
        vec![header("authorization", format!("Basic {packed}"))]
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut digits = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(digits, "{byte:02x}");
    }
    digits
}

fn header(name: &str, value: String) -> RawValue {
    let name = name.to_owned();
    RawValue { name, value }
}

#[cfg(test)]
mod tests {
    use time::Duration;
    use time::macros::datetime;

    use super::*;

    const NOW: OffsetDateTime = datetime!(2026-03-02 12:00 UTC);
    const BODY: &[u8] = br#"{"to":"ada@example.com"}"#;

    fn signer(proof: CallbackProof) -> Signer {
        Signer {
            proof,
            secret: Secret::new("made-up-word"),
        }
    }

    fn refused(answer: Answer<()>) -> String {
        let error = answer.expect_err("a refusal");
        assert_eq!(error.code, "callback_refused");
        let printed = format!("{error:?}");
        assert!(!printed.contains("made-up"), "{printed}");
        assert!(!printed.contains("example.com"), "{printed}");
        error.log
    }

    #[test]
    fn one_changed_byte_one_missing_header_and_an_old_time_are_refused() {
        let signer = signer(CallbackProof::Signed { window_minutes: 5 });
        let good = signer.request(BODY, NOW);
        assert_eq!(signer.check(&good, NOW), Ok(()));
        let mut changed = good.clone();
        changed.body.0[2] ^= 1;
        assert_eq!(refused(signer.check(&changed, NOW)), "proof");
        for place in 0..good.headers.len() {
            let mut missing = good.clone();
            missing.headers.remove(place);
            assert_eq!(refused(signer.check(&missing, NOW)), "header");
        }
        let later = NOW + Duration::minutes(5) + Duration::SECOND;
        assert_eq!(refused(signer.check(&good, later)), "time");
        let mut moved = good.clone();
        moved.headers[0].value = later.unix_timestamp().to_string();
        assert_eq!(refused(signer.check(&moved, later)), "proof");
        let mut broken = good;
        broken.headers[1].value = "é1".to_owned();
        assert_eq!(refused(signer.check(&broken, NOW)), "proof");
    }

    #[test]
    fn a_wrong_password_is_refused() {
        let signer = signer(CallbackProof::SharedSecret);
        let good = signer.request(BODY, NOW);
        assert_eq!(signer.check(&good, NOW), Ok(()));
        let other = Signer {
            secret: Secret::new("made-up-wore"),
            ..signer
        };
        assert_eq!(refused(other.check(&good, NOW)), "password");
    }
}
