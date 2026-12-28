// SPDX-License-Identifier: Apache-2.0
//! The rule for the address of sign-in and of the Ever ID issuer: an origin and nothing more.

use url::Url;

/// The names of this computer the old server knew.
const THIS_COMPUTER: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

/// The origin of `text` when it is an https origin, or an http one on this computer where `local_http` allows it. A user
/// part, a path, a query or a fragment make it no origin.
pub(super) fn origin(text: &str, local_http: bool) -> Option<Url> {
    let url = Url::parse(text).ok()?;
    let has_user =
        !url.username().is_empty() || url.password().is_some_and(|word| !word.is_empty());
    let has_more = url.path() != "/" || has_text(url.query()) || has_text(url.fragment());
    if has_user || has_more || !allowed_scheme(&url, local_http) {
        return None;
    }
    Url::parse(&url.origin().ascii_serialization()).ok()
}

fn has_text(part: Option<&str>) -> bool {
    part.is_some_and(|text| !text.is_empty())
}

fn allowed_scheme(url: &Url, local_http: bool) -> bool {
    if url.scheme() == "https" {
        return true;
    }
    let on_this_computer = url
        .host_str()
        .is_some_and(|host| THIS_COMPUTER.contains(&host));
    local_http && on_this_computer && url.scheme() == "http"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin_of(text: &str, local_http: bool) -> Option<String> {
        origin(text, local_http).map(|url| url.origin().ascii_serialization())
    }

    #[test]
    fn an_origin_is_kept_without_its_slash() {
        let https = Some("https://pinler.example.test".to_owned());
        assert_eq!(origin_of("https://pinler.example.test", false), https);
        assert_eq!(origin_of("https://pinler.example.test/", false), https);
        assert_eq!(origin_of("https://PINLER.example.test/?#", false), https);
        let port = Some("https://pinler.example.test:8443".to_owned());
        assert_eq!(origin_of("https://pinler.example.test:8443", false), port);
    }

    #[test]
    fn more_than_an_origin_is_refused() {
        for text in [
            "https://pinler.example.test/app",
            "https://pinler.example.test/?a=1",
            "https://pinler.example.test/#a",
            "https://someone@pinler.example.test",
            "https://:word@pinler.example.test",
            "ftp://pinler.example.test",
            "pinler.example.test",
            "",
        ] {
            assert_eq!(origin_of(text, true), None, "{text}");
        }
    }

    #[test]
    fn http_counts_on_this_computer_only_where_it_is_allowed() {
        for text in [
            "http://localhost:3000",
            "http://127.0.0.1:3000",
            "http://[::1]:3000",
        ] {
            assert!(origin_of(text, true).is_some(), "{text}");
            assert_eq!(origin_of(text, false), None, "{text}");
        }
        assert_eq!(origin_of("http://pinler.example.test", true), None);
    }
}
