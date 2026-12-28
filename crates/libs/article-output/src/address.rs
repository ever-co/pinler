// SPDX-License-Identifier: Apache-2.0
//! Reading the address of a link.

use std::fmt::Write;

use url::Url;

use crate::html::escape_html;

/// The address of a page on the web. An address without its scheme (`//host/path`) counts as `https`; a relative one and
/// one of another scheme are none.
pub(crate) fn web_address(href: &str) -> Option<Url> {
    let url = if href.starts_with("//") {
        Url::parse(&format!("https:{href}"))
    } else {
        Url::parse(href)
    };
    url.ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"))
}

/// The address of a link as HTML. One with a scheme that is not for links, such as `javascript`, is left out.
pub(crate) fn link_address(url: &str) -> String {
    with_schemes(url, &["http", "https", "irc", "ircs", "mailto", "xmpp"])
}

/// The address of a picture as HTML. Only `http` and `https` may stand in it.
pub(crate) fn picture_address(url: &str) -> String {
    with_schemes(url, &["http", "https"])
}

fn with_schemes(url: &str, allowed: &[&str]) -> String {
    let address = percent_encoded(url);
    let Some(colon) = address.find(':') else {
        return address;
    };
    let before = &address[..colon];
    // A colon behind one of these stands in the path, so there is no scheme.
    let relative = before.contains(['/', '?', '#']);
    let known = allowed
        .iter()
        .any(|scheme| before.eq_ignore_ascii_case(scheme));
    if relative || known {
        return address;
    }
    String::new()
}

/// An address as HTML: characters that may not stand in one are written as `%` and their bytes, those written this way
/// already stay.
pub(crate) fn percent_encoded(url: &str) -> String {
    let mut encoded = String::with_capacity(url.len());
    let mut written = 0;
    for (at, character) in url.char_indices() {
        let done = at < written;
        if done {
            continue;
        }
        if character == '%' && is_encoded(&url[at..]) {
            written = at + 3;
            encoded.push_str(&url[at..written]);
            continue;
        }
        if may_stand(character) {
            encoded.push(character);
            continue;
        }
        let mut bytes = [0; 4];
        for byte in character.encode_utf8(&mut bytes).bytes() {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    escape_html(&encoded)
}

/// Whether a text starts with `%` and two letters or digits.
fn is_encoded(text: &str) -> bool {
    let digits = text.as_bytes().get(1..3);
    digits.is_some_and(|digits| digits.iter().all(u8::is_ascii_alphanumeric))
}

fn may_stand(character: char) -> bool {
    matches!(character, '!' | '#' | '$' | '&'..=';' | '=' | '?'..='Z' | '_' | 'a'..='z' | '~')
}
