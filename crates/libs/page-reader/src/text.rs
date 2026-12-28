// SPDX-License-Identifier: Apache-2.0
//! Texts of a page on one line, and their cuts.

use std::fmt::Write as _;

use ever_pinler_text_rules::characters::is_space;

/// The start of a text on one line: a row of spaces is one, and none stand at its ends. No more is read than `most`
/// units of UTF-16 need, so a page cannot make its reader copy the same long text again and again.
pub fn one_line<'a>(pieces: impl Iterator<Item = &'a str>, most: usize) -> String {
    let mut line = String::new();
    let mut units = 0;
    let mut is_apart = false;
    for sign in pieces.flat_map(str::chars) {
        if is_space(sign) {
            is_apart = !line.is_empty();
            continue;
        }
        if is_apart {
            line.push(' ');
            units += 1;
            is_apart = false;
        }
        line.push(sign);
        units += sign.len_utf16();
        if units > most {
            return cut(&line, most);
        }
    }
    line
}

/// The first units of UTF-16 of a text. Half of an emoji is written as JSON writes it, since a text cannot hold it.
#[must_use]
pub fn cut(text: &str, most: usize) -> String {
    let mut kept = String::new();
    let mut left = most;
    for sign in text.chars() {
        let units = sign.len_utf16();
        if units > left {
            if left == 1 {
                let mut halves = [0; 2];
                sign.encode_utf16(&mut halves);
                let _ = write!(kept, "\\u{:x}", halves[0]);
            }
            break;
        }
        kept.push(sign);
        left -= units;
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_of_many_lines_becomes_one() {
        let pieces = ["\n  Many ", "\t spaces\u{a0}", "inside ", " "];
        assert_eq!(one_line(pieces.into_iter(), 100), "Many spaces inside");
        assert_eq!(one_line([" ", "\n"].into_iter(), 100), "");
        assert_eq!(one_line(["ab cd"].into_iter(), 3), "ab ");
        assert_eq!(one_line(["ab cd"].into_iter(), 5), "ab cd");
    }

    #[test]
    fn a_cut_counts_units_of_utf_16() {
        assert_eq!(cut("a\u{1f600}b", 4), "a\u{1f600}b");
        assert_eq!(cut("a\u{1f600}b", 3), "a\u{1f600}");
        assert_eq!(cut("a\u{1f600}b", 2), "a\\ud83d");
        assert_eq!(cut("a\u{1f600}b", 1), "a");
    }
}
