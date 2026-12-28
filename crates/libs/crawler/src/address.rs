// SPDX-License-Identifier: Apache-2.0
//! The addresses a crawl works with.

use url::Url;

/// The longest address a crawl reads.
pub const LONGEST_ADDRESS: usize = 2048;

/// The address a link or a sitemap names, as a crawl keeps it: an address of the web without a fragment.
///
/// An address with a name or a password in it is none: a crawl never signs in with what a page says.
pub fn read(text: &str, base: &Url) -> Option<Url> {
    let mut url = base.join(text.trim()).ok()?;
    let is_web = matches!(url.scheme(), "http" | "https") && url.host_str().is_some();
    let signs_in = !url.username().is_empty() || url.password().is_some();
    if !is_web || signs_in || url.as_str().len() > LONGEST_ADDRESS {
        return None;
    }
    url.set_fragment(None);
    Some(url)
}

/// Whether a text names something a crawl does not open, such as a mail address, instead of an address that is wrong.
pub(crate) fn is_other_kind(text: &str) -> bool {
    let text = text.trim();
    let Some((scheme, _)) = text.split_once(':') else {
        return false;
    };
    let scheme = scheme.to_ascii_lowercase();
    let is_scheme = scheme.starts_with(|first: char| first.is_ascii_alphabetic())
        && scheme
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'));
    is_scheme && !matches!(scheme.as_str(), "http" | "https")
}

/// The host with its port, under which the rules and the speed of a site are kept.
pub fn origin(url: &Url) -> String {
    url.origin().ascii_serialization()
}

/// The path with the query, as rules for crawlers compare it.
pub fn path_and_query(url: &Url) -> String {
    match url.query() {
        Some(query) => format!("{}?{query}", url.path()),
        None => url.path().to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        Url::parse("https://example.com/shop/shoes?page=2#top").expect("an address")
    }

    #[test]
    fn a_link_is_read_from_its_page() {
        let read = |text| read(text, &base()).map(String::from);
        assert_eq!(
            read(" ../about#team ").as_deref(),
            Some("https://example.com/about")
        );
        assert_eq!(
            read("?page=3").as_deref(),
            Some("https://example.com/shop/shoes?page=3")
        );
        assert_eq!(
            read("//cdn.example.com/a").as_deref(),
            Some("https://cdn.example.com/a")
        );
        assert_eq!(
            read("").as_deref(),
            Some("https://example.com/shop/shoes?page=2")
        );
    }

    #[test]
    fn what_is_no_page_of_the_web_is_left_out() {
        let long = format!("/{}", "a".repeat(LONGEST_ADDRESS));
        let others = [
            "mailto:a@example.com",
            "javascript:void(0)",
            "https://",
            "https://name:word@example.com/",
            "ftp://example.com/",
            long.as_str(),
        ];
        for text in others {
            assert_eq!(read(text, &base()), None, "{text}");
        }
        assert!(is_other_kind("mailto:a@example.com"));
        assert!(is_other_kind(" tel:+441234 "));
        assert!(!is_other_kind("https://"));
        assert!(!is_other_kind("/a:b"));
    }

    #[test]
    fn rules_compare_the_path_with_the_query() {
        assert_eq!(path_and_query(&base()), "/shop/shoes?page=2");
        assert_eq!(origin(&base()), "https://example.com");
    }
}
