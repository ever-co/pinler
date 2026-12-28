// SPDX-License-Identifier: Apache-2.0
//! Words of a supplier that a person will read. A sign that turns the writing direction or controls a terminal could
//! make a link look like another one, so each becomes a space.

use ever_pinler_text_rules::characters::is_space;

/// Whether a character shows nothing and changes how the ones around it are shown.
pub(crate) fn is_unsafe(character: char) -> bool {
    let turns = matches!(
        character,
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    );
    turns || character.is_control()
}

/// The words on one line, cut to `most` UTF-16 units and never inside a character.
pub(crate) fn shown(text: &str, most: usize) -> String {
    let mut line = String::with_capacity(text.len().min(4 * most));
    let mut units = 0;
    let mut gap = false;
    for character in text.trim_matches(is_gap).chars() {
        if is_gap(character) {
            gap = true;
            continue;
        }
        if std::mem::take(&mut gap) {
            units += 1;
            if units > most {
                break;
            }
            line.push(' ');
        }
        units += character.len_utf16();
        if units > most {
            break;
        }
        line.push(character);
    }
    line
}

fn is_gap(character: char) -> bool {
    is_unsafe(character) || is_space(character)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_stand_on_one_line_without_hidden_signs() {
        assert_eq!(shown("  a\tb\n\n c\u{202e}d\u{0} ", 100), "a b c d");
        assert_eq!(shown("\u{200f}\u{feff}", 100), "");
        assert_eq!(shown("zero\u{200b}width", 100), "zero\u{200b}width");
    }

    #[test]
    fn a_cut_leaves_whole_characters() {
        assert_eq!(shown("ab cd", 3), "ab ");
        assert_eq!(shown("ab cd", 2), "ab");
        assert_eq!(shown("a\u{1f600}b", 2), "a");
        assert_eq!(shown("a\u{1f600}b", 3), "a\u{1f600}");
        assert_eq!(shown("abc", 0), "");
    }
}
