// SPDX-License-Identifier: Apache-2.0
//! Links a supplier sends. A person will click them, so only plain web addresses pass.

use ever_pinler_host_rules::belongs_to_site;
use serde_json::Value;
use url::Url;

const SEARCH_ENGINE: &str = "google.com";
const LEADS_ON: &[&str] = &["/goto", "/url"];

/// The address, when it is one of `http` or `https` without a name and a password in it.
#[must_use]
pub fn safe_link(value: Option<&Value>) -> Option<Url> {
    let url = Url::parse(value?.as_str()?).ok()?;
    let is_web = matches!(url.scheme(), "http" | "https");
    let signs_in =
        !url.username().is_empty() || url.password().is_some_and(|word| !word.is_empty());
    (is_web && !signs_in).then_some(url)
}

/// Whether an address is one of the search engine's own, which only leads on to the page. It says nothing about who
/// published that page.
#[must_use]
pub fn is_search_redirect(url: &Url) -> bool {
    belongs_to_site(host_of(url), SEARCH_ENGINE) && LEADS_ON.contains(&url.path())
}

/// The host of an address without the dot that may close it.
pub(crate) fn host_of(url: &Url) -> &str {
    let host = url.host_str().unwrap_or_default();
    host.strip_suffix('.').unwrap_or(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(text: &str) -> Option<String> {
        safe_link(Some(&Value::from(text))).map(String::from)
    }

    #[test]
    fn only_plain_web_addresses_are_links() {
        assert_eq!(
            link("https://Example.com").as_deref(),
            Some("https://example.com/")
        );
        assert_eq!(
            link(" http://example.com/a b ").as_deref(),
            Some("http://example.com/a%20b")
        );
        for refused in [
            "store.example.com",
            "/a",
            "",
            "javascript:alert(1)",
            "ftp://example.com/",
            "https://name@example.com/",
            "https://name:word@example.com/",
        ] {
            assert_eq!(link(refused), None, "{refused}");
        }
        assert_eq!(safe_link(Some(&Value::from(7))), None);
        assert_eq!(safe_link(None), None);
    }

    #[test]
    fn a_redirect_of_the_search_engine_is_known_by_its_host_and_its_exact_path() {
        let redirects = |text: &str| is_search_redirect(&Url::parse(text).expect("a url"));
        for leads_on in [
            "https://www.google.com/goto?id=1",
            "https://google.com/url?q=x",
            "https://www.google.com./url",
        ] {
            assert!(redirects(leads_on), "{leads_on}");
        }
        for page in [
            "https://www.google.com/url/",
            "https://www.google.com/search",
            "https://notgoogle.com/url",
            "https://google.com.example/url",
        ] {
            assert!(!redirects(page), "{page}");
        }
    }
}
