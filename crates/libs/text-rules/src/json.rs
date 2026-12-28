// SPDX-License-Identifier: Apache-2.0
//! JSON that other people's pages hold.

use std::borrow::Cow;

/// The JSON with `\ufffd` where a text was cut in the middle of a character. The old language keeps the half; the reader
/// refuses the whole document for it.
pub fn with_whole_characters(text: &str) -> Cow<'_, str> {
    let mut whole = String::new();
    let mut done = 0;
    let mut at = 0;
    while let Some(found) = text[at..].find('\\') {
        let start = at + found;
        at = match code_unit(text, start) {
            Some(0xd800..=0xdbff) if is_second_half(code_unit(text, start + 6)) => start + 12,
            Some(0xd800..=0xdfff) => {
                whole.push_str(&text[done..start]);
                whole.push_str("\\ufffd");
                done = start + 6;
                done
            }
            Some(_) => start + 6,
            None => after_escape(text, start),
        };
    }
    if done == 0 {
        return Cow::Borrowed(text);
    }
    whole.push_str(&text[done..]);
    Cow::Owned(whole)
}

/// The number of an escape such as `\u00e9`.
fn code_unit(text: &str, start: usize) -> Option<u16> {
    let digits = text.get(start..start + 6)?.strip_prefix("\\u")?;
    u16::from_str_radix(digits, 16).ok()
}

fn is_second_half(unit: Option<u16>) -> bool {
    matches!(unit, Some(0xdc00..=0xdfff))
}

/// Where the text goes on behind a backslash and the character it stands before.
fn after_escape(text: &str, backslash: usize) -> usize {
    let escaped = text[backslash + 1..].chars().next();
    backslash + 1 + escaped.map_or(0, char::len_utf8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_half_character_becomes_a_mark_and_a_whole_one_stays() {
        let whole = r#"{"a":"\ud83d\ude00 \u00e9 \\ud83d"}"#;
        assert!(matches!(with_whole_characters(whole), Cow::Borrowed(_)));
        let halves = r#"["\ud83d","\ude00\ud83d x"]"#;
        assert_eq!(
            with_whole_characters(halves),
            r#"["\ufffd","\ufffd\ufffd x"]"#
        );
    }
}
