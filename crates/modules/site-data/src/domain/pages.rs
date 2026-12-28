// SPDX-License-Identifier: Apache-2.0
//! Which rows of a source are kept: only pages on the project's host or below it, and inside an address property.

/// The host of a full address, in lower case, and whether it carries a user or a password.
fn host_and_user(address: &str) -> Option<(String, bool)> {
    let lower = address.to_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let (user, host_and_port) = match authority.rsplit_once('@') {
        Some((_, host)) => (true, host),
        None => (false, authority),
    };
    let host = host_and_port.split(':').next().unwrap_or_default();
    (!host.is_empty()).then(|| (host.to_owned(), user))
}

/// Whether a host is the site's host or one below it.
fn on_site(host: &str, site_host: &str) -> bool {
    host == site_host || host.ends_with(&format!(".{site_host}"))
}

/// What a connection reads and keeps.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Site<'a> {
    /// The host of the project's site.
    pub(crate) host: &'a str,
    /// The address every kept page starts with, for a property of an address prefix.
    pub(crate) prefix: Option<&'a str>,
}

impl Site<'_> {
    /// Whether a search row of this page is kept: a full `http` or `https` address on the site, without a user or a
    /// password, inside the prefix where there is one.
    #[must_use]
    pub(crate) fn keeps_address(self, page: &str) -> bool {
        let Some((host, user)) = host_and_user(page) else {
            return false;
        };
        let inside = self.prefix.is_none_or(|prefix| page.starts_with(prefix));
        !user && on_site(&host, self.host) && inside
    }

    /// Whether a visit row of this landing page is kept: a path, or a full address the site keeps.
    #[must_use]
    pub(crate) fn keeps_landing_page(self, page: &str) -> bool {
        page.starts_with('/') || self.keeps_address(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pages_on_the_site_are_kept_as_before() {
        let site = Site {
            host: "example.com",
            prefix: None,
        };
        let kept = [
            "https://example.com/",
            "http://www.example.com/shoes?x=1",
            "https://shop.example.com:8443/a",
        ];
        for page in kept {
            assert!(site.keeps_address(page), "{page}");
        }
        let dropped = [
            "https://notexample.com/",
            "https://example.com.evil.test/",
            "ftp://example.com/",
            "https://user:secret@example.com/",
            "/shoes",
        ];
        for page in dropped {
            assert!(!site.keeps_address(page), "{page}");
        }
    }

    #[test]
    fn a_prefix_property_keeps_only_its_addresses() {
        let site = Site {
            host: "shop.example.org",
            prefix: Some("https://shop.example.org/en/"),
        };
        assert!(site.keeps_address("https://shop.example.org/en/shoes"));
        assert!(!site.keeps_address("https://shop.example.org/de/shoes"));
        assert!(
            site.keeps_landing_page("/de/shoes"),
            "a path of a visit is the site's own"
        );
        assert!(!site.keeps_landing_page("https://elsewhere.example.net/"));
    }
}
