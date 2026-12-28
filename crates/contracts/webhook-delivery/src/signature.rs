// SPDX-License-Identifier: Apache-2.0
//! The headers that carry an event, and its two signatures.
//!
//! The standard one: `webhook-id`, `webhook-timestamp` and `webhook-signature: v1,<base64>`, the HMAC-SHA256 of
//! `<id>.<timestamp>.<body>` keyed with the key of the secret.
//!
//! The one of the first release, which customers' sites were written from: `pinler-event`, `pinler-delivery` and
//! `pinler-signature: t=<timestamp>,v1=<hex>`, the HMAC-SHA256 of `<timestamp>.<body>` keyed with the whole text of
//! the secret, `whsec_` included.
//!
//! While a site changes from one secret to the next, both headers hold two signatures, of the new secret and of the one
//! before, and a site takes the event when any of them is right: `v1,<base64> v1,<base64>` and
//! `t=<timestamp>,v1=<hex>,v1=<hex>`. With one secret they read as they always did.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::contract::CallError;
use hmac::{Hmac, KeyInit as _, Mac as _};
use sha2::Sha256;

use crate::failure::codes;
use crate::{Delivery, DeliveryId, Secrets};

/// Says the body is JSON.
pub const CONTENT_TYPE: &str = "content-type";
/// The name of the event, as the first release sent it.
pub const PINLER_EVENT: &str = "pinler-event";
/// The id of the delivery, as the first release sent it.
pub const PINLER_DELIVERY: &str = "pinler-delivery";
/// The signature of the first release.
pub const PINLER_SIGNATURE: &str = "pinler-signature";
/// The id of the delivery, the standard way.
pub const WEBHOOK_ID: &str = "webhook-id";
/// The time of the signature in seconds since 1970, the standard way.
pub const WEBHOOK_TIMESTAMP: &str = "webhook-timestamp";
/// The standard signature.
pub const WEBHOOK_SIGNATURE: &str = "webhook-signature";

/// A key the hash cannot take. Any length can key HMAC, so it is not expected.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the secret cannot key a signature")]
pub struct SignError;

impl From<SignError> for CallError {
    fn from(error: SignError) -> Self {
        Self::permanent(codes::BAD_DELIVERY, error.to_string())
    }
}

fn mac(key: &[u8], parts: &[&[u8]]) -> Result<Vec<u8>, SignError> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).map_err(|_| SignError)?;
    for part in parts {
        mac.update(part);
    }
    Ok(mac.finalize().into_bytes().to_vec())
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    text
}

/// `t=<timestamp>,v1=<hex>`, the signature of the first release, with one `v1` for each secret.
pub fn old<'a>(
    secrets: impl Into<Secrets<'a>>,
    timestamp: i64,
    body: &str,
) -> Result<String, SignError> {
    let time = timestamp.to_string();
    let parts: [&[u8]; 3] = [time.as_bytes(), b".", body.as_bytes()];
    let mut header = format!("t={timestamp}");
    for secret in secrets.into().each() {
        let mac = mac(secret.reveal().as_bytes(), &parts)?;
        header.push_str(",v1=");
        header.push_str(&hex(&mac));
    }
    Ok(header)
}

/// `v1,<base64>`, the standard signature, one for each secret with a space between them.
pub fn standard<'a>(
    secrets: impl Into<Secrets<'a>>,
    id: &DeliveryId,
    timestamp: i64,
    body: &str,
) -> Result<String, SignError> {
    let signed = format!("{id}.{timestamp}.");
    let parts: [&[u8]; 2] = [signed.as_bytes(), body.as_bytes()];
    let mut signatures = Vec::new();
    for secret in secrets.into().each() {
        signatures.push(format!(
            "v1,{}",
            STANDARD.encode(mac(secret.key(), &parts)?)
        ));
    }
    Ok(signatures.join(" "))
}

/// Every header a delivery carries.
#[must_use]
pub fn headers(delivery: &Delivery) -> Vec<(String, String)> {
    let id = delivery.id.to_string();
    let signed = &delivery.signed;
    let headers = [
        (CONTENT_TYPE, "application/json".to_owned()),
        (PINLER_EVENT, delivery.event.to_string()),
        (PINLER_DELIVERY, id.clone()),
        (PINLER_SIGNATURE, signed.old.clone()),
        (WEBHOOK_ID, id),
        (WEBHOOK_TIMESTAMP, signed.timestamp.to_string()),
        (WEBHOOK_SIGNATURE, signed.standard.clone()),
    ];
    headers
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WebhookSecret;
    use crate::secret::made_up::{KEY, first_release};

    const TIMESTAMP: i64 = 1_772_442_000;
    const ID: &str = "0195a000-0000-7000-8000-00000000d001";
    const BODY: &str =
        r#"{"id":"0195a000-0000-7000-8000-000000000001","kind":"news","slug":"first-light"}"#;

    /// The key of the example of the standard.
    const EXAMPLE_KEY: [u8; 24] = [
        11, 97, 85, 176, 20, 8, 134, 187, 28, 10, 25, 80, 32, 197, 126, 111, 155, 18, 98, 202, 104,
        111, 186, 3,
    ];

    fn id(text: &str) -> DeliveryId {
        DeliveryId::new(text).expect("an id")
    }

    #[test]
    fn the_standard_signature_matches_the_example_of_the_standard() {
        let text = format!("whsec_{}", STANDARD.encode(EXAMPLE_KEY));
        let secret = WebhookSecret::parse(&text).expect("the secret of the example");
        let body = r#"{"email":"test@example.com","username":"test_user"}"#;
        let signature = standard(
            &secret,
            &id("msg_27UH4WbU6Z5A5EzD8u03UvzRbpk"),
            1_649_367_553,
            body,
        );
        assert_eq!(
            signature.as_deref(),
            Ok("v1,tZ1I4/hDygAJgO5TYxiSd6Sd0kDW6hPenDe+bTa3Kkw=")
        );
    }

    #[test]
    fn a_secret_of_the_first_release_signs_both_ways() {
        let secret = first_release();
        assert_eq!(
            old(&secret, TIMESTAMP, BODY).as_deref(),
            Ok("t=1772442000,v1=aa8e993a58e23dac472852e4778ecebbebe1db92613204d7cf700d4697356d12")
        );
        assert_eq!(
            standard(&secret, &id(ID), TIMESTAMP, BODY).as_deref(),
            Ok("v1,k5uDQWEPhuDowkfId3fgzPsgDetLmWC1M65gcuZLEtQ=")
        );
    }

    #[test]
    fn the_old_signature_is_keyed_with_the_whole_text() {
        let secret = WebhookSecret::from_key(&KEY);
        assert_eq!(
            old(&secret, TIMESTAMP, BODY).as_deref(),
            Ok("t=1772442000,v1=add05d14132222fb01cc8e758c43696fffccbde5dca8e2e41fe242a2df1cdb8f")
        );
        assert_eq!(
            standard(&secret, &id(ID), TIMESTAMP, BODY).as_deref(),
            Ok("v1,k5uDQWEPhuDowkfId3fgzPsgDetLmWC1M65gcuZLEtQ=")
        );
    }

    #[test]
    fn a_changing_secret_signs_with_the_new_one_and_with_the_one_before() {
        let (new, before) = (WebhookSecret::from_key(&[9; 32]), first_release());
        let both = Secrets::changing(&new, &before);
        let time = format!("t={TIMESTAMP},");
        let alone = |secret: &WebhookSecret| {
            let old = old(secret, TIMESTAMP, BODY).expect("a signature");
            let standard = standard(secret, &id(ID), TIMESTAMP, BODY).expect("a signature");
            (old.replace(&time, ""), standard)
        };
        let (new, before) = (alone(&new), alone(&before));
        assert_ne!(new, before);
        assert_eq!(
            old(both, TIMESTAMP, BODY),
            Ok(format!("{time}{},{}", new.0, before.0))
        );
        assert_eq!(
            standard(both, &id(ID), TIMESTAMP, BODY),
            Ok(format!("{} {}", new.1, before.1))
        );
    }
}
