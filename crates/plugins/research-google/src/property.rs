// SPDX-License-Identifier: Apache-2.0
//! The property at Search Console and what it covers. A domain property, `sc-domain:example.com`, covers the domain and
//! every host below it. One with an address covers what starts with it: the same protocol, host, port and path. A
//! property at Google Analytics is a number, with a host behind it where one of the sites it measures is meant.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_host_rules::{belongs_to_site, is_host_name};
use url::Url;

const DOMAIN_MARK: &str = "sc-domain:";
/// The longest number of a property at Google Analytics.
const LONGEST_NUMBER: usize = 20;

/// A property of Google Analytics as an account names it: `4242`, or `4242/shop.example.com` for one of its sites.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AnalyticsProperty {
    pub(crate) number: String,
    pub(crate) host: Option<String>,
}

impl AnalyticsProperty {
    /// Reads a property, or nothing when it is none.
    pub(crate) fn read(written: &str) -> Option<Self> {
        let (number, host) = match written.split_once('/') {
            Some((number, host)) => (number, Some(host)),
            None => (written, None),
        };
        let is_property = is_number(number) && host.is_none_or(is_host_name);
        is_property.then(|| Self {
            number: number.to_owned(),
            host: host.map(str::to_lowercase),
        })
    }

    /// The number and the site of a property a project took from the list. A number alone names no site, because the
    /// streams of a property, and their order, change.
    pub(crate) fn chosen(id: &str) -> Answer<(String, String)> {
        let property = Self::read(id);
        let chosen = property.and_then(|property| Some((property.number, property.host?)));
        chosen.ok_or_else(|| {
            let log = format!("{id:?} is no site of a property of Google Analytics");
            CallError::permanent("unknown_property", log)
        })
    }
}

/// The id of one of the sites a property of Google Analytics measures.
pub(crate) fn site_id(number: &str, host: &str) -> String {
    format!("{number}/{host}")
}

pub(crate) fn is_number(text: &str) -> bool {
    (1..=LONGEST_NUMBER).contains(&text.len()) && text.bytes().all(|sign| sign.is_ascii_digit())
}

/// A property as Search Console names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SearchProperty {
    /// A domain with every host below it.
    Domain(String),
    /// Everything below an address.
    Prefix { address: Url, host: String },
}

impl SearchProperty {
    /// Reads the name of a property, or nothing when Search Console has no such form.
    pub(crate) fn read(written: &str) -> Option<Self> {
        if let Some(domain) = written.strip_prefix(DOMAIN_MARK) {
            let is_domain = is_host_name(domain);
            return is_domain.then(|| Self::Domain(domain.to_lowercase()));
        }
        let address = Url::parse(written).ok()?;
        let host = address.host_str().filter(|host| is_host_name(host))?;
        let host = host.to_owned();
        let is_plain =
            is_web(&address) && is_empty(address.query()) && is_empty(address.fragment());
        is_plain.then_some(Self::Prefix { address, host })
    }

    /// Whether figures of this site can be in the property. One with an address holds its own host alone.
    pub(crate) fn covers(&self, site: &str) -> bool {
        match self {
            Self::Domain(domain) => belongs_to_site(site, domain),
            Self::Prefix { host, .. } => host == site,
        }
    }

    /// Whether a page is one of `site` and in the property. Google answers with the pages of the property, and this
    /// makes sure of it.
    pub(crate) fn holds(&self, page: &str, site: &str) -> bool {
        let page = Url::parse(page).ok().filter(is_web);
        page.is_some_and(|page| is_below(&page, site) && self.contains(&page))
    }

    /// Whether an address is in the property.
    pub(crate) fn contains(&self, page: &Url) -> bool {
        match self {
            Self::Domain(domain) => is_below(page, domain),
            Self::Prefix { address, .. } => page.as_str().starts_with(address.as_str()),
        }
    }
}

/// Whether the host of a page is this one or below it.
fn is_below(page: &Url, site: &str) -> bool {
    page.host_str()
        .is_some_and(|host| belongs_to_site(host, site))
}

/// An address of a page that nobody signs in to with a name in it.
fn is_web(address: &Url) -> bool {
    let has_name = !address.username().is_empty() || !is_empty(address.password());
    matches!(address.scheme(), "http" | "https") && !has_name
}

fn is_empty(part: Option<&str>) -> bool {
    part.is_none_or(str::is_empty)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_property_is_a_domain_or_a_plain_address() {
        for name in [
            "sc-domain:example.com",
            "sc-domain:Shop.Example.com",
            "https://example.com/",
            "http://example.com:8080/shop/",
            "https://example.com",
            "https://example.com/?",
            "https://example.com/#",
        ] {
            assert!(SearchProperty::read(name).is_some(), "{name}");
        }
        for name in [
            "",
            "example.com",
            "sc-domain:",
            "sc-domain:https://example.com",
            "sc-domain:exa_mple.com",
            "SC-DOMAIN:example.com",
            "ftp://example.com/",
            "https://name@example.com/",
            "https://name:word@example.com/",
            "https://example.com/?a=1",
            "https://example.com/#a",
            "https://[::1]/",
            "https://exa_mple.com/",
        ] {
            assert_eq!(SearchProperty::read(name), None, "{name}");
        }
    }

    #[test]
    fn a_property_of_analytics_is_a_number_and_maybe_a_host() {
        for (written, number, host) in [
            ("4242", "4242", None),
            ("4242/Shop.example.com", "4242", Some("shop.example.com")),
        ] {
            let property = AnalyticsProperty::read(written).expect("a property");
            assert_eq!(
                (property.number.as_str(), property.host.as_deref()),
                (number, host)
            );
        }
        for wrong in [
            "",
            "properties/4242",
            "4242/",
            "4242/a/b",
            "42 42",
            "123456789012345678901",
        ] {
            assert_eq!(AnalyticsProperty::read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_project_takes_a_site_and_no_number_alone() {
        let id = site_id("4242", "shop.example.com");
        let chosen = ("4242".to_owned(), "shop.example.com".to_owned());
        assert_eq!(AnalyticsProperty::chosen(&id), Ok(chosen));
        for wrong in ["4242", "4242/", "shop.example.com"] {
            let refused = AnalyticsProperty::chosen(wrong).expect_err("refused");
            assert_eq!(refused.code, "unknown_property", "{wrong}");
        }
    }

    #[test]
    fn a_domain_covers_the_hosts_below_it_and_an_address_its_own_host() {
        let covers = |name: &str, site: &str| {
            SearchProperty::read(name).is_some_and(|property| property.covers(site))
        };
        for (name, site, is_covered) in [
            ("sc-domain:example.com", "example.com", true),
            ("sc-domain:Example.com", "www.example.com", true),
            ("sc-domain:example.com", "myexample.com", false),
            ("sc-domain:www.example.com", "example.com", false),
            ("https://example.com/shop/", "example.com", true),
            ("https://EXAMPLE.com/", "example.com", true),
            ("https://example.com/", "www.example.com", false),
        ] {
            assert_eq!(covers(name, site), is_covered, "{name} {site}");
        }
    }

    #[test]
    fn a_page_is_in_the_property_and_of_the_site() {
        let holds = |name: &str, page: &str| {
            let property = SearchProperty::read(name);
            property.is_some_and(|property| property.holds(page, "example.com"))
        };
        for (name, page, is_held) in [
            ("sc-domain:example.com", "http://www.example.com/a", true),
            ("sc-domain:example.com", "https://EXAMPLE.com", true),
            ("sc-domain:example.com", "https://myexample.com/", false),
            ("sc-domain:example.com", "https://a@example.com/", false),
            ("sc-domain:example.com", "ftp://example.com/", false),
            ("sc-domain:example.com", "/a", false),
            ("sc-domain:example.com", "", false),
            (
                "https://example.com/shop/",
                "https://example.com/shop/a",
                true,
            ),
            (
                "https://example.com/shop/",
                "https://example.com/shop",
                false,
            ),
            (
                "https://example.com/shop/",
                "http://example.com/shop/a",
                false,
            ),
            ("https://example.com/", "https://example.com:8443/", false),
        ] {
            assert_eq!(holds(name, page), is_held, "{name} {page}");
        }
    }
}
