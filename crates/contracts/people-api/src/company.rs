// SPDX-License-Identifier: Apache-2.0
//! A company, known by the domain of its addresses.

use ever_pinler_mail_api::Address;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::check::{host_name, is_at_or_below};

/// The domain of a company in the one form it is kept: small letters, letters of other scripts in ASCII, no `www.`.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(extend("format" = "hostname"))]
pub struct CompanyDomain(String);

impl TryFrom<String> for CompanyDomain {
    type Error = NoDomain;

    fn try_from(text: String) -> Result<Self, NoDomain> {
        Self::read(&text)
    }
}

impl From<CompanyDomain> for String {
    fn from(domain: CompanyDomain) -> Self {
        domain.0
    }
}

/// A text that is no domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoDomain;

impl std::fmt::Display for NoDomain {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("must be a domain")
    }
}

impl std::error::Error for NoDomain {}

impl CompanyDomain {
    /// Reads one as somebody wrote it.
    pub fn read(text: &str) -> Result<Self, NoDomain> {
        let name = host_name(text).ok_or(NoDomain)?;
        let without_www = name.strip_prefix("www.").filter(|rest| rest.contains('.'));
        Ok(Self(without_www.unwrap_or(&name).to_owned()))
    }

    /// The domain.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this address is one of the company: at its domain or below it.
    #[must_use]
    pub fn has(&self, address: &Address) -> bool {
        is_at_or_below(address.domain(), &self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_company_has_every_address_at_its_domain_and_below() {
        for (text, domain) in [
            ("example.com", "example.com"),
            (" WWW.Example.com. ", "example.com"),
            ("www.com", "www.com"),
        ] {
            let read = CompanyDomain::read(text).expect("a domain");
            assert_eq!(read.as_str(), domain, "{text:?}");
        }
        for text in ["", "example", "ada@example.com", "https://example.com"] {
            assert_eq!(CompanyDomain::read(text), Err(NoDomain), "{text:?}");
        }
        let company = CompanyDomain::read("example.com").expect("a domain");
        let has = |text: &str| company.has(&Address::parse(text).expect("an address"));
        assert!(has("ada@example.com") && has("ada@mail.example.com"));
        assert!(!has("ada@notexample.com") && !has("ada@example.org"));
    }
}
