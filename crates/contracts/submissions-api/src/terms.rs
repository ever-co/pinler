// SPDX-License-Identifier: Apache-2.0
//! The words a page shows when it lists the product.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::ProductProfile;

/// Hosts that serve many products, where only the path names this one.
const SHARED_HOSTS: [&str; 7] = [
    "github.com",
    "gitlab.com",
    "bitbucket.org",
    "codeberg.org",
    "npmjs.com",
    "pypi.org",
    "huggingface.co",
];

/// What a listing page shows when it lists the product.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListingTerms {
    /// The name of the product.
    pub name: String,
    /// The name, then the addresses.
    pub terms: Vec<String>,
    /// The website by its host, and the repository without `https://`.
    pub addresses: Vec<String>,
}

impl ListingTerms {
    /// The terms of a profile.
    #[must_use]
    pub fn of(profile: &ProductProfile) -> Self {
        let addresses = product_addresses(
            profile.website_url.as_deref(),
            profile.repository_url.as_deref(),
        );
        let mut terms = vec![profile.name.clone()];
        terms.extend(addresses.iter().cloned());
        Self {
            name: profile.name.clone(),
            terms,
            addresses,
        }
    }
}

/// The addresses a page shows when it lists the product: its website and its repository.
///
/// A website counts by its host without `www.`, since a listing may link any of its pages. A shared host shows on
/// almost every page, so a website there counts with its path, and not at all without one.
#[must_use]
pub fn product_addresses(website: Option<&str>, repository: Option<&str>) -> Vec<String> {
    let mut addresses = Vec::new();
    if let Some(site) = website.and_then(website_address) {
        addresses.push(site);
    }
    if let Some(repository) = repository {
        let bare = repository.strip_prefix("https://").unwrap_or(repository);
        addresses.push(bare.to_owned());
    }
    addresses
}

fn website_address(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    let host = parsed.host_str()?;
    let host = host.strip_prefix("www.").unwrap_or(host);
    if !SHARED_HOSTS.contains(&host) {
        return Some(host.to_owned());
    }
    let path = parsed.path().trim_end_matches('/');
    if path.is_empty() {
        return None;
    }
    Some(format!("{host}{path}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_website_counts_by_its_host() {
        let both = product_addresses(
            Some("https://www.Example.com/pricing"),
            Some("https://github.com/example-org/pg-bridge"),
        );
        assert_eq!(both, ["example.com", "github.com/example-org/pg-bridge"]);
    }

    #[test]
    fn a_shared_host_counts_with_its_path_and_not_without() {
        let path = product_addresses(Some("https://huggingface.co/example/model/"), None);
        assert_eq!(path, ["huggingface.co/example/model"]);
        let bare = product_addresses(Some("https://github.com/"), None);
        assert_eq!(bare, Vec::<String>::new());
        let none = product_addresses(None, None);
        assert_eq!(none, Vec::<String>::new());
    }
}
