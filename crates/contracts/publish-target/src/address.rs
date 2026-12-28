// SPDX-License-Identifier: Apache-2.0
//! What can be the address of a site, by the rule and in the sentences of the first release. A module checks an address
//! before it keeps one, and a plugin before it calls one.

use url::Url;

/// The setting that opens the network of the installation to sites, and lets a site stand on plain HTTP. Only the value
/// `true` does.
pub const PRIVATE_HOSTS: &str = "PINLER_CONTENT_WEBHOOK_PRIVATE_HOSTS";

/// The address as it is kept: the origin and the folder of the site, without a slash at its end. `private_hosts` says
/// whether [`PRIVATE_HOSTS`] is on.
pub fn site_address(entered: &str, private_hosts: bool) -> Result<String, &'static str> {
    let whole = Url::parse(entered)
        .map_err(|_| "Enter the full address of the site, starting with https://.")?;
    let is_taken = match whole.scheme() {
        "https" => true,
        "http" => private_hosts,
        _ => false,
    };
    if !is_taken {
        return Err("The site address must start with https://.");
    }
    if !whole.username().is_empty() || whole.password().is_some_and(|word| !word.is_empty()) {
        return Err("Leave the user name and password out of the address.");
    }
    let has_more = |part: Option<&str>| part.is_some_and(|part| !part.is_empty());
    if has_more(whole.query()) || has_more(whole.fragment()) {
        return Err("Leave the part after ? or # out of the site address.");
    }
    let folder = whole.path().trim_end_matches('/');
    Ok(format!("{}{folder}", whole.origin().ascii_serialization()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_kept_with_its_folder_and_without_a_slash_at_its_end() {
        for (entered, kept) in [
            ("https://Blog.Example.com", "https://blog.example.com"),
            ("https://example.com/", "https://example.com"),
            ("https://example.com/blog//", "https://example.com/blog"),
            (
                "https://example.com:8443/a/b",
                "https://example.com:8443/a/b",
            ),
            ("https://example.com:443/?#", "https://example.com"),
        ] {
            assert_eq!(site_address(entered, false), Ok(kept.to_owned()));
        }
    }

    #[test]
    fn plain_http_is_for_the_network_of_the_operator() {
        let plain = "http://10.0.0.7:8080/blog";
        assert_eq!(
            site_address(plain, false),
            Err("The site address must start with https://.")
        );
        assert_eq!(site_address(plain, true), Ok(plain.to_owned()));
        assert_eq!(
            site_address("ftp://example.com", true),
            Err("The site address must start with https://.")
        );
    }

    #[test]
    fn what_is_no_address_of_a_site_says_what_to_change() {
        for (entered, sentence) in [
            (
                "example.com",
                "Enter the full address of the site, starting with https://.",
            ),
            (
                "",
                "Enter the full address of the site, starting with https://.",
            ),
            (
                "https://editor:word@example.com",
                "Leave the user name and password out of the address.",
            ),
            (
                "https://example.com/?p=1",
                "Leave the part after ? or # out of the site address.",
            ),
            (
                "https://example.com/#top",
                "Leave the part after ? or # out of the site address.",
            ),
        ] {
            assert_eq!(site_address(entered, false), Err(sentence), "{entered}");
        }
    }
}
