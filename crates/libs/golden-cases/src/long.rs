// SPDX-License-Identifier: Apache-2.0
//! Texts too long to stand in a case file. The file holds their digest, so a test makes the text again.

use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// A text with more UTF-16 units than this stands as its digest.
const LONGEST: usize = 1000;
/// How many characters of its start and its end stand beside the digest.
const SHOWN: usize = 24;

/// A text of a case, whole or as its digest.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum CaseText {
    /// The text itself.
    Whole(String),
    /// What the file holds of a long one.
    Digest {
        /// The SHA-256 of its UTF-8 bytes.
        sha256: String,
    },
}

impl CaseText {
    /// The text of the case. A long one is looked for among the texts the test made.
    #[must_use]
    pub fn among(self, made: &[String]) -> String {
        match self {
            Self::Whole(text) => text,
            Self::Digest { sha256 } => {
                let same = made.iter().find(|text| digest(text) == sha256);
                let none = || format!("no made text has the digest {sha256}");
                same.cloned().unwrap_or_else(none)
            }
        }
    }
}

/// An answer as a case file writes it: every long text inside it becomes its length, digest, start and end.
#[must_use]
pub fn with_digests(value: Value) -> Value {
    match value {
        Value::String(text) if units(&text) > LONGEST => shrunk(&text),
        Value::Array(items) => items.into_iter().map(with_digests).collect(),
        Value::Object(members) => {
            let members = members.into_iter();
            Value::Object(
                members
                    .map(|(name, value)| (name, with_digests(value)))
                    .collect(),
            )
        }
        other => other,
    }
}

/// What a case file holds of a list or an object whose JSON text is too long for it.
#[must_use]
pub fn json_digest(json: &str) -> Value {
    json!({ "jsonLength": units(json), "sha256": digest(json) })
}

fn shrunk(text: &str) -> Value {
    let starts: String = text.chars().take(SHOWN).collect();
    let after_start = text.chars().count().saturating_sub(SHOWN);
    let ends: String = text.chars().skip(after_start).collect();
    json!({ "length": units(text), "sha256": digest(text), "starts": starts, "ends": ends })
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

fn digest(text: &str) -> String {
    use std::fmt::Write;

    let mut hexadecimal = String::with_capacity(64);
    for byte in Sha256::digest(text.as_bytes()) {
        let _ = write!(hexadecimal, "{byte:02x}");
    }
    hexadecimal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_becomes_its_digest() {
        let long = "x".repeat(1001);
        let shrunk = with_digests(json!({ "texts": ["short", long] }));
        assert_eq!(shrunk["texts"][0], "short");
        assert_eq!(shrunk["texts"][1]["length"], 1001);
        assert_eq!(shrunk["texts"][1]["starts"], "x".repeat(24));
    }

    #[test]
    fn a_digest_is_looked_up_among_the_made_texts() {
        let made = ["one".to_owned(), "two".to_owned()];
        let case: CaseText =
            serde_json::from_value(json!({ "sha256": digest("two"), "length": 3 })).unwrap();
        assert_eq!(case.among(&made), "two");
        assert_eq!(CaseText::Whole("three".to_owned()).among(&made), "three");
    }
}
