// SPDX-License-Identifier: Apache-2.0
//! What is wrong with a text, each place with a sentence.

use ever_pinler_core::problem::{FieldProblem, Problem};

use crate::refusals::check_template;

/// Collects everything that is wrong, so a person reads it at once.
#[derive(Debug, Default)]
pub(crate) struct Wrong {
    problems: Vec<FieldProblem>,
    /// Whether somebody is still writing, so that what is missing is not wrong yet.
    is_draft: bool,
}

impl Wrong {
    /// For a text somebody is still writing.
    pub(crate) fn in_a_draft() -> Self {
        Self {
            is_draft: true,
            ..Self::default()
        }
    }

    pub(crate) fn add(&mut self, path: &str, message: impl Into<String>) {
        self.problems.push(FieldProblem {
            path: path.to_owned(),
            message: message.into(),
        });
    }

    /// Notes something that is not there yet.
    pub(crate) fn missing(&mut self, path: &str, message: &str) {
        if !self.is_draft {
            self.add(path, message);
        }
    }

    /// Notes characters no reader sees in words that stay in one line.
    pub(crate) fn one_line(&mut self, path: &str, text: &str) {
        if text
            .chars()
            .any(|letter| letter.is_control() || is_a_mark(letter))
        {
            self.add(path, "must be one line of words that can be shown");
        }
    }

    /// Notes a text over its length.
    pub(crate) fn length(&mut self, path: &str, text: &str, most: usize) {
        self.count(path, length(text), most);
    }

    /// Notes a length that was counted already.
    pub(crate) fn count(&mut self, path: &str, length: usize, most: usize) {
        if length > most {
            let sentence = format!("This text is too long: {length} of {most} characters.");
            self.add(path, sentence);
        }
    }

    /// Nothing, or the refusal with everything that is wrong.
    pub(crate) fn finish(self) -> Result<(), Problem> {
        if self.problems.is_empty() {
            return Ok(());
        }
        Err(check_template(self.problems))
    }
}

/// Two characters that belong to no language. The library that reads Markdown puts them around the places for values, so a
/// text never holds one.
pub(crate) const fn is_a_mark(letter: char) -> bool {
    matches!(letter, '\u{E000}' | '\u{E001}')
}

/// How long a text is, as a browser counts it.
pub(crate) fn length(text: &str) -> usize {
    text.encode_utf16().count()
}
