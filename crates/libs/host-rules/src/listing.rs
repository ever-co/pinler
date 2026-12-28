// SPDX-License-Identifier: Apache-2.0
//! What a listing on another site may link to name a product.

use url::Url;

/// Hosts that serve many products, where only the path names one.
pub const SHARED_HOSTS: [&str; 7] = [
    "github.com",
    "gitlab.com",
    "bitbucket.org",
    "codeberg.org",
    "npmjs.com",
    "pypi.org",
    "huggingface.co",
];

/// A text that is no web address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("Invalid URL")]
pub struct InvalidAddress;

/// What a listing must link to name a website. It is the host, since any page of the site counts. On a shared host it is
/// the host with the path, and nothing without a path.
pub fn website_address(address: &str) -> Result<Option<String>, InvalidAddress> {
    let url = Url::parse(address).map_err(|_| InvalidAddress)?;
    let host = host_without_www(&url);
    if !SHARED_HOSTS.contains(&host) {
        return Ok(Some(host.to_owned()));
    }
    let path = url.path().trim_end_matches('/');
    let named = !path.is_empty();
    Ok(named.then(|| format!("{host}{path}")))
}

/// Whether a link leads to one of these places, or to a page inside it.
pub fn points_at<T: AsRef<str>>(link: &str, places: &[T]) -> bool {
    let Ok(url) = Url::parse(link) else {
        return false;
    };
    let whole = format!("{}{}", host_without_www(&url), url.path()).to_lowercase();
    let target = whole.trim_end_matches('/');
    places.iter().any(|place| {
        let wanted = place.as_ref().to_lowercase();
        let rest = target.strip_prefix(wanted.as_str());
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

fn host_without_www(url: &Url) -> &str {
    let host = url.host_str().unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(host)
}
