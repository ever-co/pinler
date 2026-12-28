// SPDX-License-Identifier: Apache-2.0
//! One address per page.

use ever_pinler_text_rules::characters::trim;
use serde::Serialize;
use url::Url;

use crate::competitor::has_scheme;
use crate::site::{bare_host, is_public_host};

/// The one address a page is known by, and its host.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PageAddress {
    /// The address, always `https`.
    pub address: String,
    /// The host without `www.`.
    pub host: String,
}

/// The address of the whole site of a host.
pub fn site_address(host: &str) -> String {
    format!("https://{host}/")
}

/// The one address of a page: no fragment, no sign-in, no campaign parameters and no slash at the end of a path.
///
/// The same page is found from two answers or two runs, and must be one page then. Pages are read over `https` only, so
/// an `http` address stands for its `https` one.
pub fn page_address(text: &str) -> Option<PageAddress> {
    let mut url = Url::parse(trim(text)).ok()?;
    if !matches!(url.scheme(), "https" | "http") {
        return None;
    }
    let host = bare_host(url.host_str()?);
    if !is_public_host(&host) {
        return None;
    }
    url.set_scheme("https").ok()?;
    url.set_fragment(None);
    url.set_username("").ok()?;
    url.set_password(None).ok()?;
    remove_campaign(&mut url);
    let no_query = url.query().is_none_or(str::is_empty);
    let ends_in_slash = url.path().len() > 1 && url.path().ends_with('/');
    let mut address = String::from(url);
    if no_query && ends_in_slash {
        // With an empty query this takes the `?` and leaves the slash. Stored addresses were made this way.
        address.pop();
    }
    Some(PageAddress { address, host })
}

/// A query without campaign parameters stays as it was written. One that has them is written anew without them.
fn remove_campaign(url: &mut Url) {
    let all: Vec<(String, String)> = url.query_pairs().into_owned().collect();
    let kept: Vec<&(String, String)> = all.iter().filter(|(name, _)| !is_campaign(name)).collect();
    if kept.len() == all.len() {
        return;
    }
    if kept.is_empty() {
        url.set_query(None);
        return;
    }
    url.query_pairs_mut().clear().extend_pairs(kept);
}

fn is_campaign(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let known = ["gclid", "fbclid", "msclkid", "mc_cid", "mc_eid"].contains(&lower.as_str());
    let source = lower.strip_prefix("utm_").is_some_and(|rest| {
        let allowed = |byte: u8| byte.is_ascii_lowercase() || byte == b'_';
        !rest.is_empty() && rest.bytes().all(allowed)
    });
    known || source
}

/// The page a pasted line stands for: an address, or a bare site such as `example.com` for the whole site.
pub fn imported_address(line: &str) -> Option<PageAddress> {
    let text = trim(line);
    if text.is_empty() {
        return None;
    }
    if has_scheme(text) {
        return page_address(text);
    }
    let host = bare_host(text.trim_end_matches('/'));
    if is_public_host(&host) {
        return Some(PageAddress {
            address: site_address(&host),
            host,
        });
    }
    page_address(&format!("https://{text}"))
}

/// Whether an address stands for a whole site and not for one of its pages.
pub fn is_site_address(address: &str) -> bool {
    let Ok(url) = Url::parse(address) else {
        return false;
    };
    url.path() == "/" && url.query().is_none_or(str::is_empty)
}
