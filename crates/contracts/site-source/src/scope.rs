// SPDX-License-Identifier: Apache-2.0
//! What a property covers: the two forms of a Search Console property, whether a scope is well made, and whether it
//! covers the site of a project.

use url::Url;

use crate::{PropertyScope, ScopeKind};

/// What a domain property of Search Console starts with.
const DOMAIN_PROPERTY: &str = "sc-domain:";
/// The longest host.
const LONGEST_HOST: usize = 253;
/// The longest part of a host between two dots.
const LONGEST_LABEL: usize = 63;

/// Whether a part of a host between two dots is well made: letters, digits and hyphens, no hyphen at either end.
fn is_label(label: &str) -> bool {
    let fits = (1..=LONGEST_LABEL).contains(&label.len());
    let letters = label
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    fits && letters && !label.starts_with('-') && !label.ends_with('-')
}

/// Whether a text is the full name of a host in lower case, with an ending of letters, as the old app asked of a
/// property.
fn is_host(text: &str) -> bool {
    let labels: Vec<&str> = text.split('.').collect();
    let ending = labels.last().copied().unwrap_or_default();
    let named = ending.starts_with("xn--") || ending.bytes().all(|byte| byte.is_ascii_lowercase());
    let ends_well = ending.len() >= 2 && named;
    text.len() <= LONGEST_HOST && labels.len() >= 2 && labels.into_iter().all(is_label) && ends_well
}

/// An `http` or `https` address without a user, a password, a query or a fragment, written as the address standard
/// writes it, with its host in lower case and its scheme, port and path kept.
fn clean_address(text: &str) -> Option<String> {
    let address = Url::parse(text).ok()?;
    let web = matches!(address.scheme(), "http" | "https");
    let bare = address.username().is_empty() && address.password().is_none();
    let plain = address.query().is_none() && address.fragment().is_none();
    let host = address.host_str().is_some_and(is_host);
    (web && bare && plain && host).then(|| address.as_str().to_owned())
}

/// The host of a clean address.
fn host_of(address: &str) -> Option<String> {
    let address = Url::parse(address).ok()?;
    address.host_str().map(str::to_owned)
}

/// A host without its leading `www.`.
fn without_www(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

impl PropertyScope {
    /// The scope of a Search Console property id. `sc-domain:example.com` covers the domain and every host under it;
    /// an address such as `https://example.com/shop/` covers the addresses that start with it, keeping its scheme,
    /// host, port and path. Nothing for an id of neither form, or for an address with a user name, a password, a query
    /// or a fragment.
    #[must_use]
    pub fn search_console(id: &str) -> Option<Self> {
        if let Some(domain) = id.strip_prefix(DOMAIN_PROPERTY) {
            let domain = domain.to_lowercase();
            let kind = ScopeKind::Domain;
            return is_host(&domain).then_some(Self {
                kind,
                value: domain,
            });
        }
        let value = clean_address(id)?;
        Some(Self {
            kind: ScopeKind::Prefix,
            value,
        })
    }

    /// Whether the scope is well made: a host in lower case for a domain or a site, and for a prefix a clean address
    /// written as the address standard writes it.
    #[must_use]
    pub fn is_well_made(&self) -> bool {
        match self.kind {
            ScopeKind::Domain | ScopeKind::Site => is_host(&self.value),
            ScopeKind::Prefix => {
                clean_address(&self.value).is_some_and(|clean| clean == self.value)
            }
        }
    }

    /// Whether it covers the site of a project with this host. A domain covers its own host and every host under it;
    /// a prefix covers the project whose host is the host of its address, as the old app had it; a site covers its
    /// host with or without `www.`. A scope that is not well made covers nothing.
    #[must_use]
    pub fn covers_site(&self, site_host: &str) -> bool {
        if !self.is_well_made() {
            return false;
        }
        let site_host = site_host.to_lowercase();
        let value = self.value.as_str();
        match self.kind {
            ScopeKind::Domain => site_host == value || site_host.ends_with(&format!(".{value}")),
            ScopeKind::Prefix => host_of(value).is_some_and(|host| host == site_host),
            ScopeKind::Site => without_www(&site_host) == without_www(value),
        }
    }

    /// Whether it holds the figures of this site and of no other: a domain those of its own host, and a prefix or a
    /// site those of the project it covers.
    #[must_use]
    pub fn is_of_site(&self, site_host: &str) -> bool {
        let is_part = self.kind == ScopeKind::Domain && site_host.to_lowercase() != self.value;
        !is_part && self.covers_site(site_host)
    }

    /// The address every kept page starts with, for a prefix.
    #[must_use]
    pub fn prefix(&self) -> Option<&str> {
        (self.kind == ScopeKind::Prefix).then_some(self.value.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn domain(value: &str) -> PropertyScope {
        PropertyScope {
            kind: ScopeKind::Domain,
            value: value.to_owned(),
        }
    }

    fn prefix(value: &str) -> PropertyScope {
        PropertyScope {
            kind: ScopeKind::Prefix,
            value: value.to_owned(),
        }
    }

    #[test]
    fn the_two_forms_of_a_search_console_property_are_read_as_before() {
        let read = [
            ("sc-domain:example.com", Some(domain("example.com"))),
            ("sc-domain:Example.COM", Some(domain("example.com"))),
            (
                "https://example.com/shop/",
                Some(prefix("https://example.com/shop/")),
            ),
            (
                "http://Shop.Example.com:8080/en",
                Some(prefix("http://shop.example.com:8080/en")),
            ),
            ("https://example.com", Some(prefix("https://example.com/"))),
        ];
        for (id, scope) in read {
            assert_eq!(PropertyScope::search_console(id), scope, "{id}");
        }
        let refused = [
            "sc-domain:",
            "sc-domain:exa mple.com",
            "sc-domain:localhost",
            "sc-domain:example.com.",
            "sc-domain:-example.com",
            "https://user:secret@example.com/",
            "https://user@example.com/",
            "https://example.com/?page=1",
            "https://example.com/#top",
            "ftp://example.com/",
            "https://192.0.2.10/",
            "example.com",
            "",
        ];
        for id in refused {
            assert_eq!(PropertyScope::search_console(id), None, "{id}");
        }
    }

    #[test]
    fn a_property_covers_a_project_as_before() {
        let covered = [
            ("example.com", domain("example.com")),
            ("shop.example.com", domain("example.com")),
            ("example.com", prefix("https://example.com/")),
            ("example.com", prefix("https://example.com/shop/")),
            ("example.com", prefix("http://example.com:8080/")),
        ];
        for (site, scope) in covered {
            assert!(scope.covers_site(site), "{site} by {scope:?}");
        }
        let not_covered = [
            ("example.com", domain("other.com")),
            ("shop.example.com", prefix("https://example.com/")),
            ("example.com", domain("shop.example.com")),
            ("example.com", prefix("https://www.example.com/")),
            ("notexample.com", domain("example.com")),
            ("example.com", prefix("https://example.com/?a=1")),
            ("example.com", domain("Example.com")),
        ];
        for (site, scope) in not_covered {
            assert!(!scope.covers_site(site), "{site} by {scope:?}");
        }
    }

    #[test]
    fn a_site_covers_its_host_with_or_without_www() {
        let site = PropertyScope {
            kind: ScopeKind::Site,
            value: "www.example.com".to_owned(),
        };
        assert!(site.covers_site("example.com"));
        assert!(site.covers_site("www.example.com"));
        assert!(!site.covers_site("shop.example.com"));
        assert_eq!(site.prefix(), None);
        let shop = prefix("https://example.com/shop/");
        assert_eq!(shop.prefix(), Some("https://example.com/shop/"));
    }

    #[test]
    fn a_prefix_not_written_as_the_standard_writes_it_is_not_well_made() {
        assert!(prefix("https://example.com/").is_well_made());
        assert!(!prefix("https://example.com").is_well_made());
        assert!(!prefix("https://EXAMPLE.com/").is_well_made());
        assert!(!domain("https://example.com/").is_well_made());
    }
}
