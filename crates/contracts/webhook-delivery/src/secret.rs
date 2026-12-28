// SPDX-License-Identifier: Apache-2.0
//! The secret a site checks the signatures with.

use std::fmt;

use base64::Engine as _;
use base64::alphabet;
use base64::engine::general_purpose::STANDARD;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use ever_pinler_core::secret::Secret;

const PREFIX: &str = "whsec_";

/// The first release wrote the key in the alphabet of addresses without padding; the standard writes it in the plain
/// one. Both are read, padded or not.
const READ_ANY_PADDING: GeneralPurposeConfig =
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent);
const PLAIN: GeneralPurpose = GeneralPurpose::new(&alphabet::STANDARD, READ_ANY_PADDING);
const FOR_ADDRESSES: GeneralPurpose = GeneralPurpose::new(&alphabet::URL_SAFE, READ_ANY_PADDING);

/// The secret of one webhook: `whsec_` and a key in base64.
///
/// The old signature is keyed with the whole text, the standard one with the key. Like every secret it cannot be
/// printed and cannot be turned into JSON: the caller that holds it signs with it, and a provider never sees it.
#[derive(Clone, PartialEq, Eq)]
pub struct WebhookSecret {
    text: Secret,
    key: Vec<u8>,
}

/// Why a text is no webhook secret. It never repeats the text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("a webhook secret is `whsec_` and a key in base64")]
pub struct SecretError;

impl WebhookSecret {
    /// Reads a secret.
    pub fn parse(text: &str) -> Result<Self, SecretError> {
        let encoded = text.strip_prefix(PREFIX).ok_or(SecretError)?;
        let plain = PLAIN.decode(encoded);
        let key = plain.or_else(|_| FOR_ADDRESSES.decode(encoded));
        let key = key.map_err(|_| SecretError)?;
        if key.is_empty() {
            return Err(SecretError);
        }
        Ok(Self {
            text: Secret::new(text),
            key,
        })
    }

    /// The secret of a new webhook, written the standard way so that the libraries of the standard read it.
    #[must_use]
    pub fn from_key(key: &[u8; 32]) -> Self {
        let text = format!("{PREFIX}{}", STANDARD.encode(key));
        Self {
            text: Secret::new(text),
            key: key.to_vec(),
        }
    }

    /// The whole text, `whsec_` included.
    #[must_use]
    pub fn reveal(&self) -> &str {
        self.text.reveal()
    }

    /// The key the standard signature is made with.
    #[must_use]
    pub fn key(&self) -> &[u8] {
        &self.key
    }
}

impl fmt::Debug for WebhookSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("WebhookSecret(hidden)")
    }
}

/// What a delivery is signed with: the secret of a site, and beside it the one before while the site changes to the new one.
#[derive(Debug, Clone, Copy)]
pub struct Secrets<'a> {
    new: &'a WebhookSecret,
    before: Option<&'a WebhookSecret>,
}

impl<'a> Secrets<'a> {
    /// Both secrets of a site that has a new one and may still check with the one before.
    #[must_use]
    pub const fn changing(new: &'a WebhookSecret, before: &'a WebhookSecret) -> Self {
        Self {
            new,
            before: Some(before),
        }
    }

    /// Each of them, the new one first.
    pub fn each(self) -> impl Iterator<Item = &'a WebhookSecret> {
        [Some(self.new), self.before].into_iter().flatten()
    }
}

impl<'a> From<&'a WebhookSecret> for Secrets<'a> {
    fn from(only: &'a WebhookSecret) -> Self {
        Self {
            new: only,
            before: None,
        }
    }
}

/// Made-up secrets for tests, built from bytes so that no text of a secret stands in the code.
#[cfg(test)]
pub(crate) mod made_up {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;

    use super::{PREFIX, WebhookSecret};

    /// 32 made-up bytes whose base64 holds the signs that differ between the two alphabets.
    pub(crate) const KEY: [u8; 32] = [
        251, 32, 69, 106, 143, 180, 217, 254, 35, 72, 109, 146, 183, 220, 1, 38, 75, 112, 149, 186,
        223, 4, 41, 78, 115, 152, 189, 226, 7, 44, 81, 118,
    ];

    /// The secret of [`KEY`] as the first release wrote one: base64url without padding.
    pub(crate) fn first_release() -> WebhookSecret {
        let text = format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(KEY));
        WebhookSecret::parse(&text).expect("a secret of the first release")
    }
}

#[cfg(test)]
mod tests {
    use super::made_up::{KEY, first_release};
    use super::*;

    #[test]
    fn both_alphabets_give_the_same_key() {
        let old = first_release();
        let standard = WebhookSecret::from_key(&KEY);
        assert!(old.reveal().contains('-') && !old.reveal().ends_with('='));
        assert!(standard.reveal().contains('+') && standard.reveal().ends_with('='));
        assert_eq!(old.key(), KEY);
        assert_eq!(standard.key(), KEY);
        let again = WebhookSecret::parse(standard.reveal()).expect("the same secret");
        assert_eq!(again, standard);
    }

    #[test]
    fn only_whsec_and_a_key_is_a_secret() {
        for bad in ["", "whsec_", "made-up-secret", "whsec_***", "WHSEC_AAAA"] {
            assert_eq!(WebhookSecret::parse(bad), Err(SecretError), "{bad:?}");
        }
    }

    #[test]
    fn a_secret_is_never_printed() {
        let secret = WebhookSecret::from_key(&KEY);
        assert_eq!(format!("{secret:?}"), "WebhookSecret(hidden)");
    }
}
