// SPDX-License-Identifier: Apache-2.0
//! The lines of a text, and a text on one line.

use ever_pinler_text_rules::characters::is_space;

/// The lines of a text with their spaces made single, without the empty ones.
pub fn text_lines(text: &str) -> Vec<String> {
    let lines = text.split('\n').map(one_line);
    lines.filter(|line| !line.is_empty()).collect()
}

/// A text with single spaces, and none around it.
pub(crate) fn one_line(text: &str) -> String {
    let words = text.split(is_space).filter(|word| !word.is_empty());
    words.collect::<Vec<&str>>().join(" ")
}
