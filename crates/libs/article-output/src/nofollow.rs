// SPDX-License-Identifier: Apache-2.0
//! Which links of an article search engines are asked not to follow.

use ever_pinler_host_rules::belongs_to_site;
use url::{Url, quirks};

/// The choice of a team about the links out of its site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NofollowRule {
    followed: Vec<String>,
}

impl NofollowRule {
    /// The rule of a project whose team turned the marks on: links to its own domain, to the domains the team chose and
    /// to the subdomains of both stay followed, every other link on the web is marked. While it is off there is no
    /// rule, and every link keeps its form.
    #[must_use]
    pub fn new<T: AsRef<str>>(on: bool, domain: &str, followed_domains: &[T]) -> Option<Self> {
        if !on {
            return None;
        }
        let chosen = followed_domains.iter().map(AsRef::as_ref);
        let followed = std::iter::once(domain).chain(chosen);
        Some(Self {
            followed: followed.map(ascii_domain).collect(),
        })
    }

    /// Whether a link to this address is marked `nofollow`.
    #[must_use]
    pub fn marks(&self, url: &Url) -> bool {
        let host = url.host_str().unwrap_or_default();
        !self
            .followed
            .iter()
            .any(|domain| belongs_to_site(host, domain))
    }
}

/// The host of a link arrives in its ASCII form, so a domain written with other letters is compared in that form.
fn ascii_domain(domain: &str) -> String {
    let ascii = quirks::domain_to_ascii(domain);
    if ascii.is_empty() {
        return domain.to_owned();
    }
    ascii
}
