// SPDX-License-Identifier: Apache-2.0
//! Small help with texts: cutting them, and patterns that read as the old ones did.

use ever_pinler_text_rules::length::utf16_units;
use regex::Regex;
use uuid::{Uuid, Variant};

/// How many characters the text of an id has, with its hyphens.
const ID_LENGTH: usize = 36;

/// The start of a text, at most `most` UTF-16 units long. A character that would be cut in two is left out.
pub(crate) fn cut(text: &str, most: usize) -> &str {
    let mut length = 0;
    let end = text.char_indices().find(|(_, character)| {
        length += character.len_utf16();
        length > most
    });
    end.map_or(text, |(end, _)| &text[..end])
}

/// Whether a text is longer than `most` UTF-16 units.
pub(crate) fn is_longer(text: &str, most: usize) -> bool {
    utf16_units(text) > most
}

/// The id a caller wrote with its hyphens. An id of no known version is none.
pub(crate) fn id_of(text: &str) -> Option<Uuid> {
    let id = Uuid::try_parse(text)
        .ok()
        .filter(|_| text.len() == ID_LENGTH)?;
    let is_versioned =
        matches!(id.get_version_num(), 1..=8) && id.get_variant() == Variant::RFC4122;
    (is_versioned || id.is_nil() || id.is_max()).then_some(id)
}

/// A pattern of the old app, written in lower case. `\b` and `\d` know ASCII only, and `\s` counts the byte order mark
/// as a space and U+0085 as none.
pub(crate) fn pattern(source: &str) -> Option<Regex> {
    let source = source
        .replace(r"\b", r"(?-u:\b)")
        .replace(r"\d", "[0-9]")
        .replace(r"\s", r"[\s\x{feff}&&[^\x{85}]]")
        .replace(r"\S", r"[[^\s\x{feff}]\x{85}]");
    Regex::new(&source).ok()
}

/// Every place where the pattern fits, whatever the case of its ASCII letters.
pub(crate) fn matches<'t>(pattern: Option<&Regex>, text: &'t str) -> Vec<&'t str> {
    let Some(pattern) = pattern else {
        return Vec::new();
    };
    let lower = text.to_ascii_lowercase();
    let found = pattern.find_iter(&lower);
    found.map(|found| &text[found.range()]).collect()
}

/// The first place where the pattern fits, whatever the case of its ASCII letters.
pub(crate) fn first_match<'t>(pattern: Option<&Regex>, text: &'t str) -> Option<&'t str> {
    let found = pattern?.find(&text.to_ascii_lowercase())?.range();
    Some(&text[found])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_cut_between_characters() {
        assert_eq!(cut("hello", 3), "hel");
        assert_eq!(cut("hello", 5), "hello");
        assert_eq!(cut("a💇b", 2), "a");
        assert_eq!(cut("a💇b", 3), "a💇");
        assert_eq!(cut("é", 0), "");
        assert!(is_longer("💇", 1));
        assert!(!is_longer("💇", 2));
    }

    #[test]
    fn an_id_has_its_hyphens_and_a_known_version() {
        let known = [
            "3f2b8c1e-7a4d-4e9b-9c1a-2b3c4d5e6f70",
            "3F2B8C1E-7A4D-7E9B-BC1A-2B3C4D5E6F70",
            "00000000-0000-0000-0000-000000000000",
            "ffffffff-ffff-ffff-ffff-ffffffffffff",
        ];
        let unknown = [
            "",
            "3f2b8c1e7a4d4e9b9c1a2b3c4d5e6f70",
            "{3f2b8c1e-7a4d-4e9b-9c1a-2b3c4d5e6f70}",
            "3f2b8c1e-7a4d-9e9b-9c1a-2b3c4d5e6f70",
            "3f2b8c1e-7a4d-4e9b-cc1a-2b3c4d5e6f70",
        ];
        assert!(known.iter().all(|text| id_of(text).is_some()));
        assert!(unknown.iter().all(|text| id_of(text).is_none()));
    }

    #[test]
    fn a_pattern_knows_the_letters_and_spaces_of_the_old_one() {
        let pattern = pattern(r"\bpay\s\S+\b");
        let found = |text| first_match(pattern.as_ref(), text);
        assert_eq!(found("We PAY\u{feff}Now, please"), Some("PAY\u{feff}Now"));
        assert_eq!(found("pay\u{85}now"), None);
        assert_eq!(found("épay now"), Some("pay now"));
        assert_eq!(matches(pattern.as_ref(), "pay 1 pay 2"), ["pay 1", "pay 2"]);
    }
}
