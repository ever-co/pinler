// SPDX-License-Identifier: Apache-2.0
//! The mark of something that must not change unseen.

use std::fmt::Write as _;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const DIGITS: usize = 64;

/// A SHA-256 as 64 small hexadecimal digits: of a text, a sender, a rule, or everything a yes covers.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(extend("pattern" = "^[0-9a-f]{64}$"))]
pub struct Fingerprint(String);

/// A text that is no fingerprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoFingerprint;

impl std::fmt::Display for NoFingerprint {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "must be {DIGITS} small hexadecimal digits")
    }
}

impl std::error::Error for NoFingerprint {}

impl Fingerprint {
    /// Reads one. Capital letters are refused, so two that are alike are equal.
    pub fn parse(text: impl Into<String>) -> Result<Self, NoFingerprint> {
        let text = text.into();
        let is_digit = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
        let is_one = text.len() == DIGITS && text.bytes().all(is_digit);
        is_one.then_some(Self(text)).ok_or(NoFingerprint)
    }

    /// The digits.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The digits of a SHA-256.
impl From<[u8; DIGITS / 2]> for Fingerprint {
    fn from(digest: [u8; DIGITS / 2]) -> Self {
        let mut digits = String::with_capacity(DIGITS);
        for byte in digest {
            let _ = write!(digits, "{byte:02x}");
        }
        Self(digits)
    }
}

impl TryFrom<String> for Fingerprint {
    type Error = NoFingerprint;

    fn try_from(text: String) -> Result<Self, NoFingerprint> {
        Self::parse(text)
    }
}

impl From<Fingerprint> for String {
    fn from(fingerprint: Fingerprint) -> Self {
        fingerprint.0
    }
}

impl std::fmt::Display for Fingerprint {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fingerprint_has_64_small_digits() {
        let digits = "0123456789abcdef".repeat(4);
        let read = Fingerprint::parse(digits.clone()).expect("a fingerprint");
        assert_eq!(read.as_str(), digits);
        let from_bytes = Fingerprint::from([0x0f; 32]);
        assert_eq!(from_bytes.as_str(), "0f".repeat(32));
        let written = serde_json::to_string(&read).expect("JSON");
        assert_eq!(written, format!("\"{digits}\""));
        for wrong in [
            String::new(),
            digits[1..].to_owned(),
            format!("{digits}0"),
            digits.to_uppercase(),
            format!("g{}", &digits[1..]),
        ] {
            assert_eq!(Fingerprint::parse(wrong.clone()), Err(NoFingerprint));
            let json = serde_json::to_string(&wrong).expect("JSON");
            let error = serde_json::from_str::<Fingerprint>(&json).expect_err("no digits");
            assert!(error.to_string().starts_with("must be 64 small"), "{error}");
        }
    }
}
