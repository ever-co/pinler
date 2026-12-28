// SPDX-License-Identifier: Apache-2.0
//! When two values are the same.

use unicode_normalization::UnicodeNormalization;

/// The value with one space between its words and each letter written in one way. Two values that are the same in this
/// form are the same. Whether a letter is a capital counts.
#[must_use]
pub fn tidy(value: &str) -> String {
    let words: Vec<&str> = value.split_whitespace().collect();
    words.join(" ").nfc().collect()
}
