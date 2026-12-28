// SPDX-License-Identifier: Apache-2.0
//! Which addresses may be read at all, and which site one belongs to.

use url::Url;

use crate::Failure;

/// The longest address that is read.
pub const LONGEST: usize = 2048;

/// Whether an address may be read at all: one of the web, without a name or a password inside.
#[must_use]
pub fn is_web(url: &Url) -> bool {
    let signs_in =
        !url.username().is_empty() || url.password().is_some_and(|word| !word.is_empty());
    matches!(url.scheme(), "http" | "https") && !signs_in
}

/// The address a page or an answer leads to.
///
/// # Errors
///
/// It is no address, or none of the web.
pub fn led_to(place: &str, from: &Url) -> Result<Url, Failure> {
    let url = from.join(place).map_err(|_| Failure::NoAddress)?;
    if !is_web(&url) {
        let sentence = "Only HTTP and HTTPS URLs without credentials are supported.";
        return Err(Failure::said(sentence));
    }
    Ok(url)
}

/// An address without the part after `#`.
#[must_use]
pub fn without_fragment(mut url: Url) -> Url {
    url.set_fragment(None);
    url
}

/// The site an address belongs to: its host without `www.`.
#[must_use]
pub fn site_of(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    host.strip_prefix("www.").unwrap_or(&host).to_owned()
}

/// Whether an address belongs to a site. Every name below the site does.
#[must_use]
pub fn is_on(url: &Url, site: &str) -> bool {
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let start = host.strip_suffix(site);
    start.is_some_and(|start| start.is_empty() || start.ends_with('.'))
}

/// Refuses an address that a reader of this site may not read.
///
/// # Errors
///
/// It is too long, belongs to another site, or uses a port that is none of the web.
pub fn check_scope(url: &Url, site: &str) -> Result<(), Failure> {
    if url.as_str().len() > LONGEST {
        let sentence = "The URL exceeds the 2048-character collection limit.";
        return Err(Failure::said(sentence));
    }
    let is_web_port = matches!(url.port(), None | Some(80 | 443));
    if !is_on(url, site) || !is_web_port {
        return Err(Failure::OutOfScope);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use ever_pinler_golden_cases::{CaseText, GoldenError, cases, check_refusals};

    use super::*;

    /// An address of this length, as the cases of the old code have it.
    fn long(length: usize) -> String {
        let start = "https://salon.example/";
        format!("{start}{}", "a".repeat(length - start.len()))
    }

    #[test]
    fn a_reader_stays_on_its_site() -> Result<(), GoldenError> {
        let elsewhere = long(2049).replace("salon", "other");
        let made = [long(2048), long(2049), elsewhere];
        let read = |(address, site): (CaseText, String)| {
            let any = Url::parse("https://example.com/").expect("an address");
            let url = led_to(&address.among(&made), &any);
            let scope = url.and_then(|url| check_scope(&url, &site));
            let refused = |failure: Failure| failure.in_a_crawl();
            scope.map(|()| "in scope").map_err(refused)
        };
        check_refusals(cases!("public-tools/pages-scope"), read)
    }

    #[test]
    fn www_is_the_same_site_and_a_name_below_belongs_to_it() {
        let url = |address: &str| Url::parse(address).expect("an address");
        assert_eq!(site_of(&url("https://WWW.Example.com/a")), "example.com");
        assert_eq!(
            site_of(&url("https://docs.example.com/")),
            "docs.example.com"
        );
        assert!(is_on(&url("https://docs.example.com/"), "example.com"));
        assert!(!is_on(&url("https://badexample.com/"), "example.com"));
    }
}
