// SPDX-License-Identifier: Apache-2.0
//! The seam for secrets.
//!
//! A variable a part declares as secret is read through this seam and not straight from the environment, so a desktop
//! can keep the same names in its system keychain. One provider per installation answers: the environment on a server,
//! the keychain on a desktop. The host asks for each secret by the name operators know, and hands the value to the
//! part that declared it; nobody else sees it.

pub mod failure;
#[cfg(feature = "testing")]
pub mod testing;

use std::borrow::Cow;
use std::fmt;

use ever_pinler_core::contract;
use ever_pinler_core::secret::Secret;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The name of a secret variable, as operators set it: capital letters, digits and `_`, starting with a letter.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SecretName(String);

/// Why a text is no name of a variable.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "{0:?} is no name of a variable: capital letters, digits and `_`, starting with a letter, at most 128"
)]
pub struct NameError(String);

impl SecretName {
    /// Reads a name.
    pub fn new(name: impl Into<String>) -> Result<Self, NameError> {
        let name = name.into();
        let mut bytes = name.bytes();
        let starts_well = bytes.next().is_some_and(|first| first.is_ascii_uppercase());
        let is_allowed =
            |byte: u8| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_';
        if starts_well && name.len() <= 128 && bytes.all(is_allowed) {
            return Ok(Self(name));
        }
        Err(NameError(name))
    }

    /// The name itself.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SecretName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl fmt::Debug for SecretName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "SecretName({})", self.0)
    }
}

impl TryFrom<String> for SecretName {
    type Error = NameError;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        Self::new(name)
    }
}

impl From<SecretName> for String {
    fn from(name: SecretName) -> Self {
        name.0
    }
}

impl JsonSchema for SecretName {
    fn schema_name() -> Cow<'static, str> {
        "SecretName".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "string", "pattern": "^[A-Z][A-Z0-9_]{0,127}$" })
    }
}

/// The value of a secret. It cannot be printed.
///
/// Unlike [`Secret`] it has a JSON form: a provider may run apart from the host, and the answer has to reach it. That
/// form travels between the two only and is never written down.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretValue(Secret);

impl SecretValue {
    /// Takes a value in.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(Secret::new(value))
    }

    /// The value itself. Call it where the value is used, and nowhere earlier.
    #[must_use]
    pub fn reveal(&self) -> &str {
        self.0.reveal()
    }

    /// The value as a secret of the core.
    #[must_use]
    pub fn into_secret(self) -> Secret {
        self.0
    }
}

impl From<Secret> for SecretValue {
    fn from(secret: Secret) -> Self {
        Self(secret)
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SecretValue(hidden)")
    }
}

impl Serialize for SecretValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.reveal())
    }
}

impl<'de> Deserialize<'de> for SecretValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::new)
    }
}

impl JsonSchema for SecretValue {
    fn schema_name() -> Cow<'static, str> {
        "SecretValue".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "string", "writeOnly": true })
    }
}

contract! {
    /// Where the installation keeps its secrets.
    pub trait Secrets = "secrets" @ 1, Provider {
        /// The value of one secret, when it has one. An empty value counts as none.
        fn read(SecretName) -> Option<SecretValue> as "read", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_operators_can_set() {
        for good in [
            "PINLER_CREDENTIALS_SECRET",
            "ANTHROPIC_API_KEY",
            "A",
            "PINLER_2",
        ] {
            assert_eq!(SecretName::new(good).expect(good).as_str(), good);
        }
        let long = format!("A{}", "B".repeat(128));
        for bad in [
            "",
            "pinler_secret",
            "2PINLER",
            "_PINLER",
            "PINLER SECRET",
            "PINLER-SECRET",
            &long,
        ] {
            assert!(SecretName::new(bad).is_err(), "{bad:?}");
        }
        let refused = serde_json::from_str::<SecretName>("\"pinler\"");
        assert!(refused.is_err());
    }

    #[test]
    fn a_value_is_never_printed() {
        let value = SecretValue::new("made-up-session-secret");
        assert_eq!(format!("{value:?}"), "SecretValue(hidden)");
        assert_eq!(
            format!("{:?}", Some(value.clone())),
            "Some(SecretValue(hidden))"
        );
        let json = serde_json::to_string(&value).expect("a value");
        let back: SecretValue = serde_json::from_str(&json).expect("the same value");
        assert_eq!(back.reveal(), "made-up-session-secret");
    }
}
