// SPDX-License-Identifier: Apache-2.0
//! The DNS records a service wants before it sends for a domain.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A domain in small letters, such as `news.example.com`.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
pub struct DomainName(String);

/// A text that is no domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoDomain;

impl std::fmt::Display for NoDomain {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("must be a domain in small letters, such as news.example.com")
    }
}

impl std::error::Error for NoDomain {}

impl DomainName {
    /// Reads a domain. One with letters of another script is written in its form for DNS, `xn--…`.
    pub fn parse(text: &str) -> Result<Self, NoDomain> {
        let is_long_enough = text.contains('.') && text.len() <= 253;
        if is_long_enough && text.split('.').all(is_label) {
            return Ok(Self(text.to_owned()));
        }
        Err(NoDomain)
    }

    /// The domain.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_label(label: &str) -> bool {
    let is_allowed = |character: char| {
        character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
    };
    let fits = !label.is_empty() && label.len() <= 63;
    fits && label.chars().all(is_allowed) && !label.starts_with('-') && !label.ends_with('-')
}

impl TryFrom<String> for DomainName {
    type Error = NoDomain;

    fn try_from(text: String) -> Result<Self, NoDomain> {
        Self::parse(&text)
    }
}

impl From<DomainName> for String {
    fn from(domain: DomainName) -> Self {
        domain.0
    }
}

/// A domain whose records are asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DomainAsk {
    /// The domain mails go out from.
    pub domain: DomainName,
}

/// What a service says of a domain. A service that checks no domains answers `verified` and names no record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DomainState {
    /// Whether the service sends for it now.
    pub verified: bool,
    /// The records it wants.
    pub records: Vec<DnsRecord>,
    /// A sentence for the person that belongs beside the records: what they have to do first, or what the service does to
    /// the mails of this domain that nobody asked for, such as counting opens. A plugin says it and changes nothing there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A DNS record that is wanted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DnsRecord {
    /// Its kind.
    pub kind: RecordKind,
    /// Its whole name, such as `s1._domainkey.example.com`.
    pub name: String,
    /// The value it has to have. For a mail exchange the number of its place comes first, as in `10 mx.example.com`.
    pub value: String,
    /// Whether the service found it.
    pub found: RecordFound,
}

/// The kind of a DNS record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum RecordKind {
    /// A text.
    Txt,
    /// Another name.
    Cname,
    /// Where mail for the domain goes.
    Mx,
}

/// What the service found of a record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RecordFound {
    /// It is there with its value.
    Found,
    /// The service does not find it with this value. One that cannot tell whether another value stands there says this too.
    Missing,
    /// It is there with another value.
    OtherValue {
        /// The value that is there, when the service says it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<String>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_domain_has_two_labels_in_small_letters() {
        let longest = format!("{}.example.com", "a".repeat(63));
        for good in [
            "example.com",
            "xn--bcher-kva.example",
            "a-1.b.test",
            &longest,
        ] {
            assert!(DomainName::parse(good).is_ok(), "{good}");
        }
        let over = format!("{}.example.com", "a".repeat(64));
        for wrong in [
            "",
            "example",
            "Example.com",
            "a..b",
            "-a.com",
            "a-.com",
            "a b.com",
            &over,
        ] {
            assert_eq!(DomainName::parse(wrong), Err(NoDomain), "{wrong}");
        }
    }
}
