// SPDX-License-Identifier: Apache-2.0
//! The name of a stored file, the same on every system.

use std::borrow::Cow;
use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The longest key. A provider that keeps files on a disk needs room for its own ending.
pub const LONGEST: usize = 200;

/// The ending a provider may give a file while it writes it. No key ends with it.
pub const WRITING: &str = ".part";

/// Names a system keeps for its devices, whatever follows the first dot.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// Where a file is kept: parts joined with `/`, as `acme/covers/first-light.webp`.
///
/// A part holds lower-case letters, digits, `.`, `_` and `-`, starts with a letter or a digit and does not end with a
/// dot. No part is the name a system keeps for a device, and the last does not end with [`WRITING`]. So two keys never
/// meet on a system that ignores case, and a key is a valid name on every disk.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct StorageKey(String);

/// Why a text is no key. It never repeats the text: a key may hold the name of a file a person chose.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("not a key of a stored file: {0}")]
pub struct KeyError(&'static str);

impl StorageKey {
    /// Reads a key.
    pub fn new(text: impl Into<String>) -> Result<Self, KeyError> {
        let text = text.into();
        if text.len() > LONGEST {
            return Err(KeyError("longer than 200 characters"));
        }
        text.split('/').try_for_each(part)?;
        if text.ends_with(WRITING) {
            return Err(KeyError(
                "it ends with .part, the ending of a file being written",
            ));
        }
        Ok(Self(text))
    }

    /// The key itself.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn part(part: &str) -> Result<(), KeyError> {
    let mut bytes = part.bytes();
    let starts_well = bytes.next().is_some_and(is_letter_or_digit);
    if !starts_well {
        return Err(KeyError(
            "each part starts with a lower-case letter or a digit",
        ));
    }
    let is_allowed = |byte: u8| is_letter_or_digit(byte) || matches!(byte, b'.' | b'_' | b'-');
    if !bytes.all(is_allowed) {
        return Err(KeyError(
            "a part holds lower-case letters, digits, `.`, `_` and `-` only",
        ));
    }
    if part.ends_with('.') {
        return Err(KeyError("a part does not end with a dot"));
    }
    if is_device(part) {
        return Err(KeyError("a part is a name a system keeps for a device"));
    }
    Ok(())
}

const fn is_letter_or_digit(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit()
}

fn is_device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or_default();
    let numbered = ["com", "lpt"].iter().any(|start| {
        let number = stem.strip_prefix(start);
        number.is_some_and(|number| {
            number.len() == 1 && number.bytes().all(|byte| byte.is_ascii_digit())
        })
    });
    numbered || DEVICES.contains(&stem)
}

impl fmt::Display for StorageKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl fmt::Debug for StorageKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "StorageKey({})", self.0)
    }
}

impl TryFrom<String> for StorageKey {
    type Error = KeyError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::new(text)
    }
}

impl From<StorageKey> for String {
    fn from(key: StorageKey) -> Self {
        key.0
    }
}

impl JsonSchema for StorageKey {
    fn schema_name() -> Cow<'static, str> {
        "StorageKey".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "maxLength": LONGEST,
            "pattern": "^[a-z0-9][a-z0-9._-]*(/[a-z0-9][a-z0-9._-]*)*$",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_a_name_on_every_disk() {
        let good = [
            "acme/covers/first-light.webp",
            "0195a000/exports/2026-03-02.zip",
            "a",
            "con-tents/nullable.txt",
            "com10/lpt.txt",
        ];
        for key in good {
            assert_eq!(StorageKey::new(key).expect(key).as_str(), key);
        }
        let long = "a".repeat(LONGEST + 1);
        let bad = [
            "",
            "/acme",
            "acme/",
            "acme//covers",
            "Acme/cover.webp",
            "acme/../secrets",
            "acme/./a",
            ".hidden",
            "-option",
            "acme/cover.",
            "acme/cover webp",
            "acme\\cover",
            "c:/cover",
            "acme/caf\u{e9}.webp",
            "acme/con",
            "acme/NUL.txt",
            "acme/nul.txt",
            "com1/a",
            "acme/lpt9.log",
            "acme/cover.webp.part",
            &long,
        ];
        for key in bad {
            assert!(StorageKey::new(key).is_err(), "{key:?}");
        }
    }

    #[test]
    fn a_key_reads_the_same_in_json() {
        let key = StorageKey::new("acme/covers/first-light.webp").expect("a key");
        let json = serde_json::to_string(&key).expect("a key");
        assert_eq!(json, "\"acme/covers/first-light.webp\"");
        let back: StorageKey = serde_json::from_str(&json).expect("the same key");
        assert_eq!(back, key);
        assert!(serde_json::from_str::<StorageKey>("\"../a\"").is_err());
    }
}
