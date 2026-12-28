// SPDX-License-Identifier: Apache-2.0
//! The lines of a text, and what they are when their numbers do not count.

/// The lines with words in them, without space around them.
pub(crate) fn lines(text: &str) -> Vec<&str> {
    let lines = text.lines().map(str::trim);
    lines.filter(|line| !line.is_empty()).collect()
}

/// The words of a line with one space between them: two lines with the same words are the same line.
pub(crate) fn words(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The words of a line with `#` for each number, so `14:03` and `9:59` are the same, and so are `1,204` and `999`.
pub(crate) fn shape(line: &str) -> String {
    let mut shape = String::with_capacity(line.len());
    let mut signs = line.chars().peekable();
    while let Some(sign) = signs.next() {
        if !sign.is_numeric() {
            shape.push(sign);
            continue;
        }
        shape.push('#');
        loop {
            while signs.next_if(|sign| sign.is_numeric()).is_some() {}
            let mut ahead = signs.clone();
            let is_separator = ahead
                .next()
                .is_some_and(|sign| ".,:'\u{2019}\u{a0}\u{202f}".contains(sign));
            if !is_separator || !ahead.next().is_some_and(char::is_numeric) {
                break;
            }
            signs.next();
        }
    }
    words(&shape)
}
