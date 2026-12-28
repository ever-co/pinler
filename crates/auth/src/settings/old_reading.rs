// SPDX-License-Identifier: Apache-2.0
//! How the old server read a setting: a number as its language reads a text, a length in its units, and a JSON object in
//! the order it is written. Operators have values in their settings that were read this way.

use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::Value;

/// The white space the old server dropped around a number.
fn is_old_space(sign: char) -> bool {
    matches!(
        sign,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

/// A text read as a number the way the old server did: white space around it is dropped, an empty text is 0, `0x`,
/// `0o` and `0b` give whole numbers, and `1e2` is 100. Anything else is no number.
pub(super) fn number(text: &str) -> Option<f64> {
    let trimmed = text.trim_matches(is_old_space);
    if trimmed.is_empty() {
        return Some(0.0);
    }
    if let Some((digits, base)) = base_of(trimmed) {
        return whole_in_base(digits, base);
    }
    let unsigned = trimmed.strip_prefix(['+', '-']).unwrap_or(trimmed);
    if unsigned == "Infinity" {
        let negative = trimmed.starts_with('-');
        if negative {
            return Some(f64::NEG_INFINITY);
        }
        return Some(f64::INFINITY);
    }
    let decimal = trimmed
        .chars()
        .all(|sign| sign.is_ascii_digit() || matches!(sign, '+' | '-' | '.' | 'e' | 'E'));
    if !decimal {
        return None;
    }
    trimmed.parse().ok()
}

/// The digits and the base of a number written with `0x`, `0o` or `0b`, without a sign. `None` when the text has no
/// such start.
fn base_of(text: &str) -> Option<(&str, u32)> {
    let bases = [
        ("0x", 16),
        ("0X", 16),
        ("0o", 8),
        ("0O", 8),
        ("0b", 2),
        ("0B", 2),
    ];
    bases
        .iter()
        .find_map(|(start, base)| Some((text.strip_prefix(start)?, *base)))
}

/// The digits read in their base. Once the start is written, anything but its digits is no number.
fn whole_in_base(digits: &str, base: u32) -> Option<f64> {
    let valid = !digits.is_empty() && digits.chars().all(|sign| sign.is_digit(base));
    if !valid {
        return None;
    }
    let value = digits.chars().fold(0.0, |value: f64, sign| {
        let digit = sign.to_digit(base).map_or(0.0, f64::from);
        value.mul_add(f64::from(base), digit)
    });
    Some(value)
}

/// The number as a whole number from `least` to `most`, the way the old server checked it.
pub(super) fn whole_number(value: f64, least: u32, most: u32) -> Option<u32> {
    let is_whole = value.is_finite() && value.fract() == 0.0;
    let within = value >= f64::from(least) && value <= f64::from(most);
    if !(is_whole && within) {
        return None;
    }
    // A whole number within two `u32`s is one itself.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked above"
    )]
    let whole = value as u32;
    Some(whole)
}

/// The length the old server measured: in UTF-16 units.
pub(super) fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The members of a JSON object in the order they are written. A name written twice keeps its first place and takes its
/// last value. `None` when the text is no JSON or no object.
pub(super) fn object_members(text: &str) -> Option<Vec<(String, Value)>> {
    let Members(found) = serde_json::from_str(text).ok()?;
    let mut members: Vec<(String, Value)> = Vec::with_capacity(found.len());
    for (name, value) in found {
        match members.iter_mut().find(|(kept, _)| *kept == name) {
            Some(kept) => kept.1 = value,
            None => members.push((name, value)),
        }
    }
    Some(members)
}

struct Members(Vec<(String, Value)>);

impl<'de> Deserialize<'de> for Members {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(MembersVisitor)
    }
}

struct MembersVisitor;

impl<'de> Visitor<'de> for MembersVisitor {
    type Value = Members;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Members, A::Error> {
        let mut members = Vec::new();
        while let Some(member) = map.next_entry::<String, Value>()? {
            members.push(member);
        }
        Ok(Members(members))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_number_reads_as_the_old_server_read_it() {
        let read = [
            ("24", Some(24.0)),
            (" 24 ", Some(24.0)),
            ("\u{feff}7\u{3000}", Some(7.0)),
            ("", Some(0.0)),
            ("  ", Some(0.0)),
            ("1e2", Some(100.0)),
            ("1E2", Some(100.0)),
            ("+5", Some(5.0)),
            ("-1", Some(-1.0)),
            ("1.5", Some(1.5)),
            (".5", Some(0.5)),
            ("5.", Some(5.0)),
            ("0x10", Some(16.0)),
            ("0B11", Some(3.0)),
            ("0o17", Some(15.0)),
            ("-Infinity", Some(f64::NEG_INFINITY)),
        ];
        for (text, wanted) in read {
            assert_eq!(number(text), wanted, "{text:?}");
        }
        let refused = [
            "abc",
            "x",
            "inf",
            "NaN",
            "nan",
            "1_000",
            "0x",
            "0x1g",
            "-0x10",
            "1 2",
            "\u{85}1",
            "e5",
            "--Infinity",
        ];
        for text in refused {
            assert_eq!(number(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_whole_number_stays_within_its_limits() {
        assert_eq!(whole_number(1.0, 1, 720), Some(1));
        assert_eq!(whole_number(720.0, 1, 720), Some(720));
        assert_eq!(whole_number(721.0, 1, 720), None);
        assert_eq!(whole_number(0.0, 1, 720), None);
        assert_eq!(whole_number(1.5, 1, 720), None);
        assert_eq!(whole_number(f64::INFINITY, 0, u32::MAX), None);
        assert_eq!(whole_number(-1.0, 0, 10), None);
    }

    #[test]
    fn a_length_counts_as_the_old_server_counted() {
        assert_eq!(length("abc"), 3);
        assert_eq!(length("é"), 1);
        assert_eq!(length("\u{1f600}"), 2);
    }

    #[test]
    fn an_object_keeps_its_order_and_the_last_value_of_a_name() {
        let members = object_members(r#"{"b":1,"a":2,"b":3}"#).expect("an object");
        assert_eq!(
            members,
            vec![("b".to_owned(), json!(3)), ("a".to_owned(), json!(2))]
        );
        for other in ["[]", "null", "\"acme\"", "7", "acme", "", "{"] {
            assert_eq!(object_members(other), None, "{other:?}");
        }
        assert_eq!(object_members(" {} "), Some(vec![]));
    }
}
