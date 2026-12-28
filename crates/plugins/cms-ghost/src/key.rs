// SPDX-License-Identifier: Apache-2.0
//! The key of a custom integration, and the short-lived token that stands in for it on each request.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ever_pinler_core::secret::Secret;
use hmac::{Hmac, KeyInit as _, Mac as _};
use serde::Serialize;
use sha2::Sha256;
use time::OffsetDateTime;

/// How long a token is good for. Ghost takes none that lasts longer.
const TOKEN_SECONDS: i64 = 300;
const ID_LENGTH: usize = 24;
const SECRET_LENGTH: usize = 64;

/// Whether a text can be an Admin API key: 24 and 64 hexadecimal digits in lower case, joined by a colon.
#[must_use]
pub fn is_admin_key(text: &str) -> bool {
    AdminKey::parse(text).is_some()
}

/// A key in its two parts. Only the first one is ever sent.
pub(crate) struct AdminKey {
    id: String,
    secret: Secret,
    signer: Hmac<Sha256>,
}

/// The members in the order the token always had.
#[derive(Serialize)]
struct Head<'a> {
    alg: &'static str,
    kid: &'a str,
    typ: &'static str,
}

#[derive(Serialize)]
struct Claims {
    iat: i64,
    exp: i64,
    aud: &'static str,
}

fn digits(text: &str, length: usize) -> Option<Vec<u8>> {
    let value = |digit: u8| match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        _ => None,
    };
    if text.len() != length {
        return None;
    }
    let (pairs, _) = text.as_bytes().as_chunks::<2>();
    let bytes = pairs
        .iter()
        .map(|[high, low]| Some(value(*high)? << 4 | value(*low)?));
    bytes.collect()
}

fn packed(value: &impl Serialize) -> String {
    URL_SAFE_NO_PAD.encode(serde_json::to_vec(value).unwrap_or_default())
}

impl AdminKey {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (id, secret) = text.split_once(':')?;
        digits(id, ID_LENGTH)?;
        let bytes = digits(secret, SECRET_LENGTH)?;
        Some(Self {
            id: id.to_owned(),
            secret: Secret::new(secret),
            signer: Hmac::<Sha256>::new_from_slice(&bytes).ok()?,
        })
    }

    /// The half that signs, for keeping it out of a sentence.
    pub(crate) fn secret(&self) -> &str {
        self.secret.reveal()
    }

    pub(crate) fn token(&self, now: OffsetDateTime) -> String {
        let issued = now.unix_timestamp();
        let head = Head {
            alg: "HS256",
            kid: &self.id,
            typ: "JWT",
        };
        let claims = Claims {
            iat: issued,
            exp: issued + TOKEN_SECONDS,
            aud: "/admin/",
        };
        let unsigned = format!("{}.{}", packed(&head), packed(&claims));
        let mut signer = self.signer.clone();
        signer.update(unsigned.as_bytes());
        let signature = signer.finalize().into_bytes();
        format!("{unsigned}.{}", URL_SAFE_NO_PAD.encode(signature))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use time::Duration;
    use time::macros::datetime;

    use super::*;

    const KEYS: &str = include_str!("../../../../tests/golden/content-cms/ghost-keys.json");

    fn key() -> String {
        format!("{}:{}", "a".repeat(24), "b".repeat(64))
    }

    #[test]
    fn a_key_is_taken_as_the_old_code_took_it() {
        let cases: Vec<Value> = serde_json::from_str(KEYS).expect("the recording");
        assert_eq!(cases.len(), 9);
        for case in cases {
            let text = case["key"].as_str().expect("a text");
            assert_eq!(is_admin_key(text), case["valid"] == true, "{text:?}");
        }
    }

    fn claims(token: &str) -> Value {
        let part = token.split('.').nth(1).expect("the claims");
        let bytes = URL_SAFE_NO_PAD.decode(part).expect("base64");
        serde_json::from_slice(&bytes).expect("JSON")
    }

    #[test]
    fn a_token_lives_five_minutes_and_never_holds_the_secret_half() {
        let key = AdminKey::parse(&key()).expect("a key");
        let now = datetime!(2027-01-15 08:00 UTC);
        let token = key.token(now);
        assert_eq!(
            claims(&token),
            json!({ "iat": 1_800_000_000, "exp": 1_800_000_300, "aud": "/admin/" })
        );
        assert!(!token.contains(key.secret()));
        assert_eq!(token, key.token(now + Duration::milliseconds(999)));
        assert_ne!(token, key.token(now + Duration::seconds(1)));
    }
}
