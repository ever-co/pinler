// SPDX-License-Identifier: Apache-2.0
//! Competitors, as a person types them.

use ever_pinler_text_rules::characters::trim;
use url::Url;

use crate::site::is_public_host;

/// A competitor is the host of its site, so `https://www.acme.example/pricing` and `acme.example` are the same one.
pub fn competitor_host(text: &str) -> Option<String> {
    let typed = trim(text).to_lowercase();
    let address = if has_scheme(&typed) {
        typed
    } else {
        format!("https://{typed}")
    };
    let url = Url::parse(&address).ok()?;
    let host = url.host_str()?;
    let without_www = host.strip_prefix("www.").unwrap_or(host);
    let bare = without_www.strip_suffix('.').unwrap_or(without_www);
    is_public_host(bare).then(|| bare.to_owned())
}

/// The hosts of a list, each one once and in the order they were typed. What names no site is left out.
pub fn unique_competitors<T: AsRef<str>>(list: &[T]) -> Vec<String> {
    let mut hosts: Vec<String> = Vec::new();
    for host in list
        .iter()
        .filter_map(|text| competitor_host(text.as_ref()))
    {
        if !hosts.contains(&host) {
            hosts.push(host);
        }
    }
    hosts
}

/// Whether a text starts with a protocol and two slashes.
pub(crate) fn has_scheme(text: &str) -> bool {
    let Some((scheme, _)) = text.split_once("://") else {
        return false;
    };
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'.' | b'-');
    scheme.starts_with(|first: char| first.is_ascii_alphabetic()) && scheme.bytes().all(allowed)
}
