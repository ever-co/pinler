// SPDX-License-Identifier: Apache-2.0
//! The contact page a page links to, and the e-mail addresses it shows.

use std::sync::LazyLock;

use ever_pinler_text_rules::address::page_email;
use ever_pinler_text_rules::characters::trim;
use percent_encoding::percent_decode_str;
use regex::Regex;
use url::Url;

use super::found::{Found, person_name, web_address};
use super::is_unread;
use crate::lines::one_line;
use crate::page::{Page, nothing};

const MAIL: &str = "mailto:";
const CONTACT_PATHS: [&str; 2] = ["contact", "kontakt"];
const CONTACT_WORDS: [&str; 9] = [
    "contact",
    "kontakt",
    "contacto",
    "contatti",
    "write-for-us",
    "write for us",
    "get in touch",
    "submit a tip",
    "pitch us",
];

/// An address in a running text. It takes the longest it can, so two texts that touch give one wrong address.
static ADDRESS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let label = "[A-Za-z0-9-]+";
    let pattern = format!(r"[A-Za-z0-9._%+-]+@{label}(?:\.{label})*\.[A-Za-z]{{2,}}");
    Regex::new(&pattern).ok()
});

/// One contact page of the same site: the first link whose path says contact, else the first that says so in another
/// way. The page itself is none.
pub(super) fn contact_page(page: &Page, address: &Url, written_address: &str) -> Option<String> {
    let mut first = None;
    for link in page.named("a", nothing) {
        let target = page.attribute(link, "href");
        let target = target.and_then(|written| web_address(written, address));
        let Some(target) = target.filter(|target| same_site(target, address)) else {
            continue;
        };
        let path = target.path().to_ascii_lowercase();
        if says(&path, &CONTACT_PATHS) {
            first = Some(target);
            break;
        }
        let text = one_line(&page.text(link, nothing)).to_ascii_lowercase();
        let is_named = says(&path, &CONTACT_WORDS) || says(&text, &CONTACT_WORDS);
        if is_named && first.is_none() {
            first = Some(target);
        }
    }
    first
        .map(String::from)
        .filter(|target| target != written_address)
}

fn says(lower_text: &str, words: &[&str]) -> bool {
    words.iter().any(|word| lower_text.contains(word))
}

fn same_site(left: &Url, right: &Url) -> bool {
    without_www(left) == without_www(right)
}

fn without_www(address: &Url) -> Option<&str> {
    let host = address.host_str()?;
    Some(host.strip_prefix("www.").unwrap_or(host))
}

/// The addresses of the mail links of a page, with the text of each link.
pub(super) fn mail_links(page: &Page, found: &mut Found<'_>) {
    for link in page.named("a", is_unread) {
        let target = trim(page.attribute(link, "href").unwrap_or_default());
        let Some((scheme, addresses)) = target.split_at_checked(MAIL.len()) else {
            continue;
        };
        if scheme.eq_ignore_ascii_case(MAIL) {
            let label = person_name(&page.text(link, is_unread));
            found.email(first_address(addresses), label);
        }
    }
}

/// A mail link can name several addresses, and the subject and text of a mail.
fn first_address(addresses: &str) -> Option<String> {
    let first = addresses.split(['?', ',']).next()?;
    page_email(&decoded(first)?)
}

/// The text of a part of an address, unless its code is broken.
fn decoded(text: &str) -> Option<String> {
    let mut codes = text.split('%').skip(1);
    let is_broken = codes.any(|code| !starts_with_byte(code.as_bytes()));
    if is_broken {
        return None;
    }
    let decoded = percent_decode_str(text).decode_utf8().ok()?;
    Some(decoded.into_owned())
}

fn starts_with_byte(code: &[u8]) -> bool {
    code.get(..2)
        .is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit))
}

/// The addresses the text of a page holds.
pub(super) fn written_addresses(page: &Page, found: &mut Found<'_>) {
    let Some(address) = ADDRESS.as_ref() else {
        return;
    };
    let text = page.body_text(is_unread);
    for written in address.find_iter(&text) {
        found.email(page_email(written.as_str()), None);
    }
}
