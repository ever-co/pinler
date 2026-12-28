// SPDX-License-Identifier: Apache-2.0
//! The values of one person, as a reader may see them.

use std::collections::BTreeMap;

use ever_pinler_templates_api::{FieldName, FieldValue, Filling, WhyMissing};

use crate::stranger::refused;

/// What somebody knows for a field.
pub(crate) struct Known {
    /// The words.
    pub(crate) words: String,
    /// Why no reader may see them.
    pub(crate) refused: Option<WhyMissing>,
}

/// The words somebody knows for each field, once for all its places. A yes or a no has none.
pub(crate) fn known(filling: &Filling) -> BTreeMap<&FieldName, Known> {
    let words = filling.values.iter().filter_map(|(name, value)| {
        let FieldValue::Text(text) = value else {
            return None;
        };
        let words = shown(text);
        let refused = refused(name, &words);
        let known = Known { words, refused };
        text.chars().any(is_seen).then_some((name, known))
    });
    words.collect()
}

/// Whether this person has something in a field. A "no" is nothing.
pub(crate) fn has_a_value(filling: &Filling, field: &FieldName) -> bool {
    filling.values.get(field).is_some_and(|value| match value {
        FieldValue::Text(text) => text.chars().any(is_seen),
        FieldValue::YesNo(is_yes) => *is_yes,
    })
}

/// Whether a reader sees something of this character. Imported lists are full of characters that take no place.
fn is_seen(letter: char) -> bool {
    !(takes_no_place(letter)
        || letter.is_whitespace()
        || letter.is_control()
        || is_a_filler(letter))
}

/// Letters and signs that show an empty place.
fn is_a_filler(letter: char) -> bool {
    matches!(letter, '\u{2800}' | '\u{3164}' | '\u{FFA0}')
}

/// Whether a character shows nothing, or only an empty place that is a letter for a computer.
pub(crate) fn takes_no_place(letter: char) -> bool {
    joins(letter)
        || varies(letter)
        || is_a_filler(letter)
        || matches!(
            letter,
            '\u{AD}'
                | '\u{34F}'
                | '\u{61C}'
                | '\u{115F}'..='\u{1160}'
                | '\u{17B4}'..='\u{17B5}'
                | '\u{180E}'
                | '\u{200B}'
                | '\u{200E}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}'
                | '\u{FEFF}'
                | '\u{E0000}'..='\u{E00FF}'
                | '\u{E01F0}'..='\u{E0FFF}'
        )
}

/// The two that say whether the letters beside them are joined. Persian and the scripts of India need them inside a word.
fn joins(letter: char) -> bool {
    matches!(letter, '\u{200C}'..='\u{200D}')
}

/// The ones that choose the form of the letter in front of them, as some Japanese names need it.
fn varies(letter: char) -> bool {
    matches!(
        letter,
        '\u{180B}'..='\u{180D}' | '\u{180F}' | '\u{FE00}'..='\u{FE0F}' | '\u{E0100}'..='\u{E01EF}'
    )
}

/// A value as words. What no reader sees is taken out, also the signs that turn the direction of all the text behind them. A
/// joiner stays between two letters, and one sign for a form stays behind its letter.
fn shown(value: &str) -> String {
    let value = value.replace("\r\n", "\n").replace(starts_a_line, "\n");
    let mut shown = String::with_capacity(value.len());
    let mut letters = value.chars().peekable();
    let mut before = ' ';
    while let Some(letter) = letters.next() {
        let is_kept = if is_a_filler(letter) {
            true
        } else if joins(letter) {
            let next = letters.peek().copied();
            (is_seen(before) || varies(before)) && next.is_some_and(is_seen)
        } else if varies(letter) {
            is_seen(before)
        } else {
            !takes_no_place(letter)
        };
        if is_kept {
            let is_gap = is_a_filler(letter) || (letter.is_control() && letter != '\n');
            shown.push(if is_gap { ' ' } else { letter });
            before = letter;
        }
    }
    shown
}

/// The two signs for a new line that do not count as control characters.
pub(crate) fn starts_a_line(letter: char) -> bool {
    matches!(letter, '\u{2028}'..='\u{2029}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_a_reader_sees_is_left_of_a_value() {
        let table = [
            ("A\u{200B}d\u{2060}a\u{FEFF}", "Ada"),
            ("A\u{AD}da\u{200E}", "Ada"),
            ("\u{202E}Ada\u{2066}", "Ada"),
            ("Ada\u{3164}B\u{2800}C\u{FFA0}", "Ada B C "),
            ("A\u{115F}d\u{1160}a", "Ada"),
            ("Ada\u{E0041}\u{E0042}", "Ada"),
            ("Ada\0B\tC", "Ada B C"),
            ("Ada\u{2028}B\r\nC\u{85}D", "Ada\nB\nC D"),
        ];
        for (value, expected) in table {
            assert_eq!(shown(value), expected, "{value:?}");
        }
    }

    #[test]
    fn a_joiner_and_a_sign_for_a_form_stay_where_they_have_a_letter() {
        let persian = "علی\u{200C}رضا";
        assert_eq!(shown(persian), persian);
        let japanese = "葛\u{E0100}城";
        assert_eq!(shown(japanese), japanese);
        let flame = "\u{2764}\u{FE0F}\u{200D}\u{1F525}";
        assert_eq!(shown(flame), flame);
        assert_eq!(shown("\u{200C}Ada\u{200D} B\u{200D}"), "Ada B");
        assert_eq!(shown("\u{FE0F}A\u{FE0F}\u{FE0F}\u{E0100}da"), "A\u{FE0F}da");
    }
}
