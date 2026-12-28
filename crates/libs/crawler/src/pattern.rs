// SPDX-License-Identifier: Apache-2.0
//! Patterns for paths, as rules for crawlers write them: `*` stands for any text, `$` for the end of the address.

use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};

/// A pattern that fits a path from its start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub struct Pattern {
    written: String,
    /// The texts between the stars.
    pieces: Vec<String>,
    /// Whether the pattern reaches to the end.
    is_whole: bool,
}

impl Pattern {
    /// Reads a pattern. Every text is one.
    #[must_use]
    pub fn new(written: &str) -> Self {
        let trimmed = written.trim();
        let is_whole = trimmed.ends_with('$');
        let body = trimmed.strip_suffix('$').unwrap_or(trimmed);
        Self {
            written: trimmed.to_owned(),
            pieces: body.split('*').map(comparable).collect(),
            is_whole,
        }
    }

    /// The pattern as it was written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.written
    }

    /// How specific the pattern is: the longer of two that fit counts.
    #[must_use]
    pub fn weight(&self) -> usize {
        self.written.len()
    }

    /// Whether the pattern fits a path with its query. Every star is tried once, so a long pattern takes no longer
    /// than the path times the pattern.
    #[must_use]
    pub fn fits(&self, path: &str) -> bool {
        self.fits_comparable(&comparable(path))
    }

    /// The same for a path that went through [`comparable`] already.
    pub(crate) fn fits_comparable(&self, path: &str) -> bool {
        let Some((first, others)) = self.pieces.split_first() else {
            return false;
        };
        let Some(mut rest) = path.strip_prefix(first.as_str()) else {
            return false;
        };
        let Some((last, middle)) = others.split_last() else {
            return !self.is_whole || rest.is_empty();
        };
        for piece in middle {
            let Some(found) = rest.find(piece.as_str()) else {
                return false;
            };
            rest = &rest[found + piece.len()..];
        }
        if self.is_whole {
            rest.ends_with(last.as_str())
        } else {
            rest.contains(last.as_str())
        }
    }
}

impl From<String> for Pattern {
    fn from(written: String) -> Self {
        Self::new(&written)
    }
}

impl From<Pattern> for String {
    fn from(pattern: Pattern) -> Self {
        pattern.written
    }
}

/// One way to write a path: `%7Euser` and `~user`, and `%c3%a9` and `é`, are the same. A slash or a question mark that
/// is written with a percent sign stays apart from a plain one.
pub(crate) fn comparable(path: &str) -> String {
    let mut kept = String::with_capacity(path.len());
    let mut rest = path;
    while let Some(start) = rest.find('%') {
        kept.push_str(&rest[..start]);
        rest = &rest[start..];
        let coded = coded_length(rest);
        if coded == 0 {
            kept.push('%');
            rest = &rest[1..];
            continue;
        }
        push_decoded(&mut kept, &rest[..coded]);
        rest = &rest[coded..];
    }
    kept.push_str(rest);
    kept
}

/// The bytes at the start of a text that are written with percent signs.
fn coded_length(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut length = 0;
    while let Some([b'%', first, second]) = bytes.get(length..length + 3) {
        if !first.is_ascii_hexdigit() || !second.is_ascii_hexdigit() {
            break;
        }
        length += 3;
    }
    length
}

fn push_decoded(kept: &mut String, coded: &str) {
    let reserved = |byte: u8| matches!(byte, b'/' | b'?' | b'#' | b'%' | b'*' | b'$' | b'&' | b'=');
    let decoded: Vec<u8> = percent_decode_str(coded).collect();
    let is_plain = !decoded
        .iter()
        .any(|byte| reserved(*byte) || byte.is_ascii_control());
    match String::from_utf8(decoded) {
        Ok(text) if is_plain => kept.push_str(&text),
        _ => kept.push_str(&coded.to_ascii_uppercase()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fits(pattern: &str, path: &str) -> bool {
        Pattern::new(pattern).fits(path)
    }

    #[test]
    fn a_pattern_fits_from_the_start() {
        assert!(fits("/fish", "/fish"));
        assert!(fits("/fish", "/fishheads/yummy.html"));
        assert!(!fits("/fish", "/Fish"));
        assert!(!fits("/fish", "/catfish"));
        assert!(fits("/fish/", "/fish/?id=anything"));
        assert!(!fits("/fish/", "/fish"));
        assert!(fits("/", "/anything"));
    }

    #[test]
    fn a_star_stands_for_any_text() {
        assert!(fits("/*.php", "/folder/filename.php?parameters"));
        assert!(!fits("/*.php", "/windows.PHP"));
        assert!(fits("/fish*.php", "/fishheads/catfish.php?x=1"));
        assert!(fits("*", "/"));
        assert!(fits("/a*b*c", "/a-b-c"));
        assert!(!fits("/a*b*c", "/a-c-b"));
        assert!(fits("*/private", "/shop/private/a"));
    }

    #[test]
    fn a_dollar_sign_stands_for_the_end() {
        assert!(fits("/*.php$", "/filename.php"));
        assert!(!fits("/*.php$", "/filename.php?x"));
        assert!(fits("/*.php$", "/a.php/b.php"));
        assert!(fits("/$", "/"));
        assert!(!fits("/$", "/a"));
        assert!(fits("/a*$", "/a/b/c"));
    }

    #[test]
    fn two_ways_to_write_a_path_are_one() {
        assert!(fits("/~joe/", "/%7Ejoe/index.html"));
        assert!(fits("/%7ejoe/", "/~joe/index.html"));
        assert!(fits("/caf\u{e9}", "/caf%C3%A9/menu"));
        assert!(!fits("/a/b", "/a%2fb"));
        assert!(fits("/a%2fb", "/a%2Fb.html"));
        assert!(fits("/100%", "/100%"));
    }

    #[test]
    fn many_stars_take_no_longer() {
        let pattern = Pattern::new(&format!("/{}b$", "*a".repeat(2_000)));
        assert!(!pattern.fits(&format!("/{}", "a".repeat(100_000))));
    }
}
