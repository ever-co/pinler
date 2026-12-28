// SPDX-License-Identifier: Apache-2.0
//! Classes of characters, where Rust and the old language draw the line differently.

use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

/// A space or a line end. Rust also counts U+0085 as one, and does not count the byte order mark U+FEFF.
pub fn is_space(character: char) -> bool {
    match character {
        '\u{85}' => false,
        '\u{feff}' => true,
        _ => character.is_whitespace(),
    }
}

/// A letter of any script. A vowel sign is not a letter, although Rust calls it alphabetic.
pub fn is_letter(character: char) -> bool {
    character.general_category_group() == GeneralCategoryGroup::Letter
}

/// A letter or a number of any script.
pub fn is_letter_or_number(character: char) -> bool {
    let group = character.general_category_group();
    matches!(
        group,
        GeneralCategoryGroup::Letter | GeneralCategoryGroup::Number
    )
}

/// Takes the spaces and line ends off both ends.
pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// A letter, digit or underscore of ASCII, what a pattern calls a word character.
pub(crate) fn is_ascii_word(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}
