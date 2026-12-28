// SPDX-License-Identifier: Apache-2.0
//! The host of a site, and what belongs to it.

use url::Url;

const HOST_LENGTH: usize = 253;
const LABEL_LENGTH: usize = 63;

/// Whether a host can stand for a site: at least two parts of lower-case letters, digits and inner hyphens.
pub fn is_public_host(host: &str) -> bool {
    let parts = host.split('.').count();
    parts >= 2 && host.len() <= HOST_LENGTH && host.split('.').all(is_label)
}

/// Whether a text is written as the name of a host: letters, digits and inner hyphens between dots, with or without a
/// closing dot. One part is enough, so `localhost` is a name too. An address with a protocol, a port or a path is none.
pub fn is_host_name(text: &str) -> bool {
    let name = text.strip_suffix('.').unwrap_or(text).to_ascii_lowercase();
    name.len() <= HOST_LENGTH && name.split('.').all(is_label)
}

fn is_label(label: &str) -> bool {
    let allowed = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    let hyphen_outside = label.starts_with('-') || label.ends_with('-');
    let sized = (1..=LABEL_LENGTH).contains(&label.len());
    sized && !hyphen_outside && label.bytes().all(allowed)
}

/// A host in lower case without `www.` in front and without the closing dot.
pub fn bare_host(host: &str) -> String {
    let lower = host.to_lowercase();
    let without_www = lower.strip_prefix("www.").unwrap_or(&lower);
    without_www
        .strip_suffix('.')
        .unwrap_or(without_www)
        .to_owned()
}

/// Whether a host is the site itself or one of its subdomains. Both are compared as they are written.
pub fn belongs_to_site(host: &str, site: &str) -> bool {
    let parent = host.strip_suffix(site);
    parent.is_some_and(|before| before.is_empty() || before.ends_with('.'))
}

/// The first of the blocked sites a host belongs to.
pub fn blocked_by<'a, T: AsRef<str>>(host: &str, blocked: &'a [T]) -> Option<&'a str> {
    blocked
        .iter()
        .map(AsRef::as_ref)
        .find(|site| belongs_to_site(host, site))
}

/// The host of an `https` address without `www.`. Any other address has none.
pub fn site_host(address: &str) -> Option<String> {
    let url = Url::parse(address)
        .ok()
        .filter(|url| url.scheme() == "https")?;
    let host = url.host_str()?.to_lowercase();
    Some(host.strip_prefix("www.").unwrap_or(&host).to_owned())
}

/// Whether an address is a page of a site or of one of its subdomains. Both must be `https`.
pub fn on_site(address: &str, site: &str) -> bool {
    let Some((host, own)) = site_host(address).zip(site_host(site)) else {
        return false;
    };
    belongs_to_site(&host, &own)
}

/// Why a project's domain names no host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProjectHostError {
    /// The text is no address.
    #[error("Invalid URL")]
    Invalid,
    /// The address has another protocol, or a user name.
    #[error("Only HTTP and HTTPS URLs without credentials are supported.")]
    Unsupported,
}

/// The host of a project, whose domain may be written as a whole address. It keeps `www.`.
pub fn project_host(domain: &str) -> Result<String, ProjectHostError> {
    let whole = domain.contains("://");
    let address = if whole {
        domain.to_owned()
    } else {
        format!("https://{domain}")
    };
    let url = Url::parse(&address).map_err(|_| ProjectHostError::Invalid)?;
    let web = matches!(url.scheme(), "https" | "http");
    let signs_in =
        !url.username().is_empty() || url.password().is_some_and(|word| !word.is_empty());
    if !web || signs_in {
        return Err(ProjectHostError::Unsupported);
    }
    let host = url.host_str().ok_or(ProjectHostError::Invalid)?;
    Ok(host.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_name_is_a_name_and_no_address() {
        let label = "a".repeat(LABEL_LENGTH);
        let long_label = "a".repeat(LABEL_LENGTH + 1);
        let long_name = ["abcdefg"; 32].join(".");
        assert_eq!(long_name.len(), HOST_LENGTH + 2);
        for name in [
            "example.com",
            "WWW.Other.Example",
            "localhost",
            "example.com.",
            "xn--bcher-kva.example",
            "127.0.0.1",
            &label,
        ] {
            assert!(is_host_name(name), "{name}");
        }
        for text in [
            "",
            ".",
            " example.com",
            "https://example.com",
            "example.com/a",
            "example.com:80",
            "a..example",
            "-a.example",
            "a-.example",
            "a_b.example",
            "b\u{fc}cher.example",
            "[::1]",
            &long_label,
            &long_name,
        ] {
            assert!(!is_host_name(text), "{text}");
        }
    }
}
