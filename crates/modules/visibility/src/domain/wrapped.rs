// SPDX-License-Identifier: Apache-2.0
//! Links an engine wraps around the page they lead to. Some carry the page in a parameter, as
//! `https://www.example.com/redirect?target=https%3A%2F%2Facme.test%2F` does; others lead there only by a redirect,
//! and the engine names the page's site as the link's title.

use ever_pinler_host_rules::{bare_host, belongs_to_site, is_public_host};
use url::Url;

/// The parameters a wrapper carries the page it leads to in.
const CARRIERS: &[&str] = &[
    "url",
    "u",
    "q",
    "target",
    "dest",
    "destination",
    "redirect",
    "redirect_url",
    "redirect_uri",
    "to",
    "out",
    "link",
    "goto",
];
/// How many wrappers one link may hold, one inside the other.
const MOST_LAYERS: usize = 3;

/// The page a link carries in a parameter, on another site than the link's own. A wrapper inside it is opened too.
pub(crate) fn carried(url: &str) -> Option<String> {
    let mut found = None;
    for _ in 0..MOST_LAYERS {
        let from = found.as_deref().unwrap_or(url);
        let Some(inner) = carried_once(from) else {
            break;
        };
        found = Some(inner);
    }
    found
}

fn carried_once(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    let host = bare_host(parsed.host_str()?);
    parsed.query_pairs().find_map(|(name, value)| {
        let lower = name.to_ascii_lowercase();
        if !CARRIERS.contains(&lower.as_str()) {
            return None;
        }
        let inner = Url::parse(&value).ok()?;
        let web = matches!(inner.scheme(), "https" | "http");
        let inner_host = bare_host(inner.host_str()?);
        let elsewhere = !same_site(&host, &inner_host);
        (web && elsewhere).then(|| inner.to_string())
    })
}

/// The site an engine names as the title of a link that is on another site: the link leads there by a redirect.
pub(crate) fn named_site(url: &str, title: Option<&str>) -> Option<String> {
    let named = bare_host(title?.trim());
    if !is_public_host(&named) {
        return None;
    }
    let host = bare_host(Url::parse(url).ok()?.host_str()?);
    (!same_site(&host, &named)).then_some(named)
}

/// Whether an address is on a site, or the site on the address's host.
pub(crate) fn is_on(address: &str, site: &str) -> bool {
    let host = Url::parse(address)
        .ok()
        .and_then(|parsed| parsed.host_str().map(bare_host));
    host.is_some_and(|host| same_site(&host, site))
}

fn same_site(one: &str, other: &str) -> bool {
    belongs_to_site(one, other) || belongs_to_site(other, one)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_that_carries_its_page_on_another_site_is_opened() {
        assert_eq!(
            carried("https://www.example.com/redirect?target=https%3A%2F%2Facme.test%2F")
                .as_deref(),
            Some("https://acme.test/")
        );
        assert_eq!(
            carried(
                "https://out.test/r?u=https%3A%2F%2Fwww.example.com%2Fredirect%3Ftarget%3Dhttps%253A%252F%252Facme.test%252Fpro"
            )
            .as_deref(),
            Some("https://acme.test/pro"),
            "a wrapper in a wrapper"
        );
        assert_eq!(
            carried("https://acme.test/sign-in?next=https%3A%2F%2Facme.test%2Faccount"),
            None,
            "not a carrier"
        );
        assert_eq!(
            carried("https://acme.test/go?url=https%3A%2F%2Fblog.acme.test%2Fnews"),
            None,
            "a page of its own site"
        );
        assert_eq!(
            carried("https://www.example.com/redirect?target=ftp%3A%2F%2Ffiles.test%2F"),
            None
        );
        assert_eq!(carried("https://acme.test/salons?q=booking"), None);
    }

    #[test]
    fn a_title_that_names_another_site_marks_a_redirect() {
        assert_eq!(
            named_site("https://redirect.example.com/abc", Some("acme.example.com")).as_deref(),
            Some("acme.example.com")
        );
        assert_eq!(
            named_site("https://redirect.example.com/abc", Some(" www.Acme.test ")).as_deref(),
            Some("acme.test")
        );
        assert_eq!(
            named_site("https://blog.acme.test/news", Some("acme.test")),
            None,
            "its own site"
        );
        assert_eq!(
            named_site(
                "https://redirect.example.com/abc",
                Some("Booking apps compared")
            ),
            None
        );
        assert_eq!(named_site("https://redirect.example.com/abc", None), None);
        assert!(is_on(
            "https://www.acme.example.com/salons",
            "acme.example.com"
        ));
        assert!(!is_on(
            "https://redirect.example.com/abc",
            "acme.example.com"
        ));
    }
}
