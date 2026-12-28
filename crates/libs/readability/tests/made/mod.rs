// SPDX-License-Identifier: Apache-2.0
//! The long texts of the tests, made of a few signs.

/// The texts of the old test for time: a sign or two repeated up to 100,000 characters, and long runs of spaces and lines.
pub(crate) fn slow_texts() -> Vec<String> {
    let seeds = [
        "[", "<a", "<!--", "<script", "<p", "a", "a. ", "a.", "&a", "![](", "[a](", "\n", "| ",
        "---",
    ];
    let mut texts: Vec<String> = seeds.map(|seed| up_to(100_000, seed)).into();
    texts.push(format!("{}x", " ".repeat(50_000)));
    texts.push(format!("--- {}x", " ".repeat(50_000)));
    texts.push(format!("{}[a]: x", "\n".repeat(50_000)));
    texts
}

fn up_to(length: usize, seed: &str) -> String {
    let mut text = seed.repeat(length.div_ceil(seed.len()));
    text.truncate(length);
    text
}

/// Sentences of the word "cat", with a space between them.
pub(crate) fn sentences(count: usize, words: usize) -> String {
    vec![format!("{}.", vec!["cat"; words].join(" ")); count].join(" ")
}
