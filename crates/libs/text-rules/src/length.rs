// SPDX-License-Identifier: Apache-2.0
//! The two ways the product counts a text.
//!
//! A limit on a field of a request counts [`characters`]. Everything else, such as cutting a text, counts
//! [`utf16_units`]. The two differ for an emoji: it is one character and two units.

/// How long a text is in UTF-16 units, as the web page counts it too.
pub fn utf16_units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The beginning of a text, at most this many UTF-16 units. A character that does not fit whole is left out.
pub fn first_units(text: &str, longest: usize) -> &str {
    let mut units = 0;
    let too_long = text.char_indices().find(|(_, character)| {
        units += character.len_utf16();
        units > longest
    });
    too_long.map_or(text, |(end, _)| &text[..end])
}

/// How long the check of a request takes a text for: every code point counts one, and a variation selector behind another
/// character counts nothing.
pub fn characters(text: &str) -> usize {
    let mut count = 0;
    let mut after_selector = true;
    for character in text.chars() {
        let selector = matches!(character, '\u{fe0e}' | '\u{fe0f}');
        let free = selector && !after_selector;
        if !free {
            count += 1;
        }
        after_selector = selector;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_cut_between_two_characters() {
        assert_eq!(first_units("salon", 5), "salon");
        assert_eq!(first_units("salon", 3), "sal");
        assert_eq!(first_units("éa", 1), "é");
        assert_eq!(first_units("a\u{1f600}b", 2), "a", "half an emoji");
        assert_eq!(first_units("a\u{1f600}b", 3), "a\u{1f600}");
        assert_eq!(first_units("salon", 0), "");
    }
}
