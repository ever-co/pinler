// SPDX-License-Identifier: Apache-2.0
//! What a browser sends, as it is kept: the words of somebody without what no page shows and no database takes.

use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

/// A text of one line. A new line becomes a space.
pub(crate) fn line(text: &str) -> String {
    let words = text.split(|sign: char| sign.is_control() || sign == '\u{2028}');
    let words: Vec<&str> = words.map(str::trim).filter(|one| !one.is_empty()).collect();
    let line = words.join(" ");
    if is_empty(&line) { String::new() } else { line }
}

/// A text of several lines. A browser sends a new line as two signs, and one is kept.
pub(crate) fn text(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let is_kept = |sign: &char| !sign.is_control() || matches!(sign, '\n' | '\t');
    let text: String = text.chars().filter(is_kept).collect();
    if is_empty(&text) {
        return String::new();
    }
    text.trim().to_owned()
}

/// Whether a reader sees nothing of it.
pub(crate) fn is_empty(text: &str) -> bool {
    !text.chars().any(is_seen)
}

/// Whether a reader sees something of this sign.
pub(crate) fn is_seen(sign: char) -> bool {
    let is_blank = matches!(
        sign,
        '\u{115F}' | '\u{1160}' | '\u{2800}' | '\u{3164}' | '\u{FFA0}'
    );
    let takes_no_place = matches!(
        sign.general_category(),
        GeneralCategory::Control | GeneralCategory::Format | GeneralCategory::NonspacingMark
    );
    !(is_blank || takes_no_place || sign.is_whitespace())
}

/// Digits of every script as the ten a computer counts with.
pub(crate) fn digits(text: &str) -> String {
    let of_one = |sign: char| {
        let from = match sign {
            '\u{660}'..='\u{669}' => 0x660,
            '\u{6F0}'..='\u{6F9}' => 0x6F0,
            '\u{966}'..='\u{96F}' => 0x966,
            '\u{FF10}'..='\u{FF19}' => 0xFF10,
            _ => return sign,
        };
        char::from_digit(u32::from(sign) - from, 10).unwrap_or(sign)
    };
    text.chars().map(of_one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_no_second_line_and_nothing_nobody_sees() {
        assert_eq!(line("  Ada\r\nLovelace\t "), "Ada Lovelace");
        assert_eq!(line("\u{200B}\u{FEFF} \n"), "");
        assert_eq!(line("a\0b"), "a b");
    }

    #[test]
    fn a_text_keeps_its_lines() {
        assert_eq!(text(" one\r\ntwo\rthree\u{7}\n"), "one\ntwo\nthree");
        assert_eq!(text("\r\n \u{2060}"), "");
        assert_eq!(
            text("\u{202E}abc"),
            "\u{202E}abc",
            "what somebody wrote stays"
        );
    }

    #[test]
    fn digits_of_other_scripts_are_read() {
        assert_eq!(digits("٠١٢ ۳۴ ५ ７x"), "012 34 5 7x");
    }
}
