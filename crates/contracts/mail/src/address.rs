// SPDX-License-Identifier: Apache-2.0
//! The address of a person, as a mail server takes it.

use std::borrow::Cow;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A mail address: a name, `@` and a domain, without spaces, line breaks or the signs that build a header.
///
/// It belongs to a person, so it is never printed: the debug form hides it and there is no display form. Use
/// [`Address::as_str`] where the address is sent.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Address(String);

/// Why a text is not a mail address. It never repeats the text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "not a mail address: it needs one name, `@` and a domain, without spaces or the signs <>()[]\\,;:\""
)]
pub struct AddressError;

impl Address {
    /// Reads an address. The rule is the one the alert list of the old product held its addresses to.
    pub fn parse(text: &str) -> Result<Self, AddressError> {
        let (name, domain) = text.split_once('@').ok_or(AddressError)?;
        if is_part(name) && is_part(domain) {
            return Ok(Self(text.to_owned()));
        }
        Err(AddressError)
    }

    /// The address itself, where it is sent.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The part after `@`.
    #[must_use]
    pub fn domain(&self) -> &str {
        self.0.split_once('@').map_or("", |(_, domain)| domain)
    }
}

/// One side of `@`: not empty, and none of the characters that end an address in a header.
fn is_part(part: &str) -> bool {
    const SPECIALS: &[char] = &['@', '<', '>', '(', ')', '[', ']', '\\', ',', ';', ':', '"'];
    let is_allowed = |character: char| !character.is_whitespace() && !SPECIALS.contains(&character);
    !part.is_empty() && part.chars().all(is_allowed)
}

impl std::fmt::Debug for Address {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Address(hidden)")
    }
}

impl TryFrom<String> for Address {
    type Error = AddressError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text)
    }
}

impl From<Address> for String {
    fn from(address: Address) -> Self {
        address.0
    }
}

impl JsonSchema for Address {
    fn schema_name() -> Cow<'static, str> {
        "Address".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "format": "email",
            "pattern": "^[^\\s@<>()\\[\\]\\\\,;:\"]+@[^\\s@<>()\\[\\]\\\\,;:\"]+$",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_one_name_and_one_domain() {
        for good in [
            "marie@example.com",
            "ops+alerts@mail.example.com",
            "zoë@exämple.test",
        ] {
            assert_eq!(Address::parse(good).expect(good).as_str(), good);
        }
        let refused = [
            "",
            "marie",
            "@example.com",
            "marie@",
            "marie@@example.com",
            "Ops <ops@example.com>",
            "marie@example.com\r\nBcc: all@example.com",
            "marie @example.com",
            "marie@example.com, ops@example.com",
            "\"marie\"@example.com",
        ];
        for bad in refused {
            assert_eq!(Address::parse(bad), Err(AddressError), "{bad:?}");
        }
    }

    #[test]
    fn an_address_is_never_printed() {
        let address = Address::parse("marie@example.com").expect("an address");
        assert_eq!(format!("{address:?}"), "Address(hidden)");
        assert_eq!(address.domain(), "example.com");
        let refused = Address::parse("Marie <marie@example.com>").expect_err("not plain");
        assert!(!refused.to_string().contains("marie"), "{refused}");
    }

    #[test]
    fn an_address_from_json_is_checked_as_well() {
        let read: Result<Address, _> =
            serde_json::from_str("\"ops@example.com\\nBcc: x@example.com\"");
        assert!(read.is_err());
        let back: Address = serde_json::from_str("\"ops@example.com\"").expect("an address");
        assert_eq!(
            serde_json::to_string(&back).expect("text"),
            "\"ops@example.com\""
        );
    }
}
