// SPDX-License-Identifier: Apache-2.0
//! Finds the signs of blocks that Markdown does not see, because a condition begins or ends right before them.
//!
//! In `{% if a.b %}- two` a person sees an item of a list. Markdown sees the mark of the condition first, so for it the line
//! is a paragraph, and the reader would get the sign itself. Such a text is refused, with the line of the sign.

use super::fault::{Fault, fault};
use super::fence::FENCE;
use super::token::Place;
use super::tree::Node;

/// Where a text goes on, for whoever reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Start {
    /// Whether nothing stands before it on its line, but for signs that open a quote or a list.
    begins_a_line: bool,
    /// Whether a condition begins or ends between the start of the line and here.
    is_hidden: bool,
}

impl Default for Start {
    fn default() -> Self {
        Self {
            begins_a_line: true,
            is_hidden: false,
        }
    }
}

impl Start {
    /// Where the text goes on behind this node, or the sign in it that nobody would see as one.
    pub(super) fn after(self, node: &Node) -> Result<Self, Fault> {
        match node {
            Node::Words(words, at) => self.after_words(words, *at),
            Node::Value(..) => Ok(Self {
                begins_a_line: false,
                ..self
            }),
            Node::When(when) => {
                let hidden = Self {
                    is_hidden: true,
                    ..self
                };
                let then = hidden.after_all(&when.then)?;
                let otherwise = hidden.after_all(&when.otherwise)?;
                Ok(Self {
                    begins_a_line: then.meets(otherwise),
                    is_hidden: true,
                })
            }
        }
    }

    fn after_all(self, nodes: &[Node]) -> Result<Self, Fault> {
        nodes.iter().try_fold(self, Self::after)
    }

    /// Whether a line begins behind a condition that ends so for some and so for the others. It does when it does for both,
    /// and when one of the two texts ends with a new line. After "Hi" for some and nothing for the others, a dash is a dash.
    fn meets(self, other: Self) -> bool {
        let both = self.begins_a_line && other.begins_a_line;
        let ends_a_line = |one: Self| one.begins_a_line && !one.is_hidden;
        both || ends_a_line(self) || ends_a_line(other)
    }

    fn after_words(self, words: &str, at: Place) -> Result<Self, Fault> {
        let first = words.split('\n').next().unwrap_or_default();
        if self.begins_a_line && self.is_hidden && begins_a_block(first) {
            let sentence = "has a condition right before the sign of a list, a heading, a quote, a line across or a line with :::. \
                            Put an empty line before and after the condition.";
            return Err(fault(at.line, sentence));
        }
        let Some((_, last)) = words.rsplit_once('\n') else {
            return Ok(Self {
                begins_a_line: self.begins_a_line && opens_only(first),
                ..self
            });
        };
        Ok(Self {
            begins_a_line: opens_only(last),
            is_hidden: false,
        })
    }
}

/// Whether a line begins with a sign that only counts there.
pub(super) fn begins_a_block(line: &str) -> bool {
    let first = line.split_whitespace().next().unwrap_or_default();
    let is_heading = !first.is_empty() && first.bytes().all(|byte| byte == b'#');
    let is_sign = first.starts_with('>') || first.starts_with(FENCE);
    is_sign || is_heading || is_item(first) || is_across(line)
}

/// Whether this word opens an item of a list.
fn is_item(word: &str) -> bool {
    let digits = word.strip_suffix(['.', ')']).unwrap_or_default();
    let is_number = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
    is_number || ["-", "*", "+"].contains(&word)
}

/// Whether a line is one across: three signs or more, all the same.
fn is_across(line: &str) -> bool {
    let signs: String = line.split_whitespace().collect();
    let is_one_sign = |sign: char| signs.chars().all(|letter| letter == sign);
    signs.len() >= 3 && ['-', '*', '_'].into_iter().any(is_one_sign)
}

/// Whether a line holds nothing but signs that open a quote or an item, each with its space.
fn opens_only(line: &str) -> bool {
    let mut rest = line.trim_start();
    while let Some((word, after)) = rest.split_once(char::is_whitespace) {
        if !is_item(word) && word != ">" {
            return false;
        }
        rest = after.trim_start();
    }
    rest.is_empty() || rest == ">"
}
