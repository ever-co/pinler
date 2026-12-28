// SPDX-License-Identifier: Apache-2.0
//! Turns the bytes of a page into text, with the character set its server or the page itself names.

use std::borrow::Cow;

use encoding_rs::{Encoding, UTF_8};

/// How far into a page its character set is looked for.
const LOOKED_AT: usize = 1024;

/// The text of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded<'a> {
    /// The text. Bytes that are none are replaced.
    pub text: Cow<'a, str>,
    /// The character set it was read with, in lower case.
    pub charset: String,
    /// Whether the server or the page named one.
    pub is_named: bool,
}

/// Reads a page. A byte order mark wins over the header, and the header over the page. A page that names none is
/// read as UTF-8.
#[must_use]
pub fn decode<'a>(body: &'a [u8], content_type: Option<&str>) -> Decoded<'a> {
    let from_mark = Encoding::for_bom(body).map(|(encoding, _)| encoding);
    let named = from_mark
        .or_else(|| content_type.and_then(of_header))
        .or_else(|| of_page(body));
    let encoding = named.unwrap_or(UTF_8);
    let (text, _, _) = encoding.decode(body);
    Decoded {
        text,
        charset: encoding.name().to_ascii_lowercase(),
        is_named: named.is_some(),
    }
}

fn of_header(content_type: &str) -> Option<&'static Encoding> {
    let parameters = content_type.split(';').skip(1);
    let named = parameters.filter_map(|one| one.split_once('='));
    let mut charsets = named.filter(|(name, _)| name.trim().eq_ignore_ascii_case("charset"));
    let (_, label) = charsets.next()?;
    Encoding::for_label(label.trim().trim_matches(['"', '\'']).as_bytes())
}

/// The first `charset=` of a `<meta>` at the start of the page, in both ways to write it.
fn of_page(body: &[u8]) -> Option<&'static Encoding> {
    let start = &body[..body.len().min(LOOKED_AT)];
    let start = String::from_utf8_lossy(start).to_ascii_lowercase();
    let mut rest = start.as_str();
    while let Some(found) = rest.find("<meta") {
        let tag = &rest[found..];
        let end = tag.find('>').unwrap_or(tag.len());
        if let Some(encoding) = in_tag(&tag[..end]) {
            return Some(encoding);
        }
        rest = &tag[end..];
    }
    None
}

fn in_tag(tag: &str) -> Option<&'static Encoding> {
    let (_, value) = tag.split_once("charset")?;
    let value = value.trim_start().strip_prefix('=')?;
    let value = value.trim_start().trim_start_matches(['"', '\'']);
    let ends = |character: char| character.is_whitespace() || "\"';/".contains(character);
    let label = value.split(ends).next()?;
    let encoding = Encoding::for_label(label.as_bytes())?;
    // A page that could be read this far is not written in two-byte units, whatever it says.
    let is_wide = encoding.name().starts_with("UTF-16");
    Some(if is_wide { UTF_8 } else { encoding })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_names_the_character_set() {
        let read = decode(b"caf\xe9", Some("text/html; charset=\"ISO-8859-1\""));
        assert_eq!(read.text, "caf\u{e9}");
        assert_eq!((&*read.charset, read.is_named), ("windows-1252", true));
    }

    #[test]
    fn the_page_names_it_when_the_header_does_not() {
        for page in [
            b"<html><meta name=\"a\"><META charset=windows-1251><p>\xcf".as_slice(),
            b"<meta http-equiv='Content-Type' content='text/html; charset=windows-1251'><p>\xcf",
        ] {
            let read = decode(page, Some("text/html"));
            assert!(read.text.ends_with('\u{41f}'), "{}", read.text);
            assert!(read.is_named);
        }
    }

    #[test]
    fn a_page_that_names_none_is_read_as_utf_8() {
        let read = decode("caf\u{e9}".as_bytes(), None);
        assert_eq!(
            (&*read.text, &*read.charset, read.is_named),
            ("caf\u{e9}", "utf-8", false)
        );
        assert!(!decode(b"<meta charset=nonsense>", Some("text/html; charset=x")).is_named);
    }

    #[test]
    fn a_byte_order_mark_wins() {
        let read = decode(
            b"\xef\xbb\xbfcaf\xc3\xa9",
            Some("text/html; charset=latin1"),
        );
        assert_eq!((&*read.text, &*read.charset), ("caf\u{e9}", "utf-8"));
    }
}
