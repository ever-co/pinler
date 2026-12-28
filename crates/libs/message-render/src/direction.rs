// SPDX-License-Identifier: Apache-2.0
//! Names that are written from the other side than the text around them.
//!
//! A name in Hebrew inside an English sentence takes the signs and figures behind it along: "Hello עדה, 5 boats" shows the 5
//! on the wrong side. So such a value gets a wall around it. One that runs as the text does needs none, and no mail holds
//! signs that nobody sees without a reason.

use ever_pinler_core::language::Language;

/// The wall in plain text. On a page it is a tag.
pub(crate) const BEGINS: char = '\u{2068}';
pub(crate) const ENDS: char = '\u{2069}';

/// Languages that are written from right to left.
const FROM_THE_RIGHT: [&str; 11] = [
    "ar", "ckb", "dv", "fa", "he", "iw", "ps", "sd", "ug", "ur", "yi",
];

pub(crate) fn is_from_the_right(language: Option<&Language>) -> bool {
    let language = language.map_or("", |one| one.as_str());
    let first = language.split('-').next().unwrap_or_default();
    FROM_THE_RIGHT.contains(&first)
}

/// Whether some of these words run against a text that is written from this side.
pub(crate) fn runs_against(words: &str, text_is_from_the_right: bool) -> bool {
    words.chars().any(|letter| {
        if belongs_to_the_right(letter) {
            !text_is_from_the_right
        } else {
            text_is_from_the_right && letter.is_alphabetic()
        }
    })
}

/// The blocks of Unicode whose letters run from right to left.
fn belongs_to_the_right(letter: char) -> bool {
    matches!(
        letter,
        '\u{590}'..='\u{8FF}'
            | '\u{FB1D}'..='\u{FDFF}'
            | '\u{FE70}'..='\u{FEFE}'
            | '\u{10800}'..='\u{10FFF}'
            | '\u{1E800}'..='\u{1EFFF}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_words_against_the_text_get_a_wall() {
        let table = [
            ("Ada", false, false),
            ("Ada", true, true),
            ("עדה", false, true),
            ("עדה", true, false),
            ("Ada עדה", false, true),
            ("Ada עדה", true, true),
            ("54, 20", true, false),
            ("\u{665}", false, true),
            ("李", false, false),
        ];
        for (words, from_the_right, expected) in table {
            assert_eq!(runs_against(words, from_the_right), expected, "{words}");
        }
        let language = |text: &str| Language::parse(text).expect("a language");
        for from_the_right in ["he-IL", "iw", "dv", "sd-PK", "ug"] {
            assert!(is_from_the_right(Some(&language(from_the_right))));
        }
        assert!(!is_from_the_right(Some(&language("de"))) && !is_from_the_right(None));
    }
}
