// SPDX-License-Identifier: Apache-2.0
//! Texts with `${input.name}` in them.

use serde_json::Value;

use crate::ExpressionError;
use crate::value::{has_value, text_of};

/// How many names may follow each other in one `${...}`.
const DEEPEST: usize = 8;
/// The most characters a filled text may have.
const LONGEST_TEXT: usize = 1_000_000;

/// Why a text or a value cannot be read or filled in.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TemplateError {
    /// It is not written correctly.
    #[error("{0}")]
    NotValid(String),
    /// A list or an object cannot stand inside a longer text.
    #[error("{0} is a list or an object and cannot stand inside a text")]
    NotText(String),
    /// What is filled in becomes too large.
    #[error("it becomes too large")]
    TooLarge,
    /// An expression has no answer.
    #[error("the expression {text} failed: {error}")]
    Expression {
        /// The expression.
        text: String,
        /// What went wrong.
        error: ExpressionError,
    },
}

/// A text that is ready to be filled in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    text: String,
    pieces: Vec<Piece>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Text(String),
    Value(String),
}

impl Template {
    /// Reads a text. `$${` stands for `${` itself.
    pub fn read(text: &str) -> Result<Self, TemplateError> {
        let mut pieces = Vec::new();
        let mut plain = String::new();
        let mut rest = text;
        while let Some(start) = rest.find("${") {
            let before = &rest[..start];
            let after = &rest[start + 2..];
            if let Some(before) = before.strip_suffix('$') {
                plain.push_str(before);
                plain.push_str("${");
                rest = after;
                continue;
            }
            plain.push_str(before);
            let name = after.split_once('}').filter(|(name, _)| is_path(name));
            let Some((name, after)) = name else {
                let message = format!("{text} holds a ${{ that no plain name follows");
                return Err(TemplateError::NotValid(message));
            };
            if !plain.is_empty() {
                pieces.push(Piece::Text(std::mem::take(&mut plain)));
            }
            pieces.push(Piece::Value(name.to_owned()));
            rest = after;
        }
        plain.push_str(rest);
        if !plain.is_empty() {
            pieces.push(Piece::Text(plain));
        }
        Ok(Self {
            text: text.to_owned(),
            pieces,
        })
    }

    /// How it is written.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The names it asks for.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.pieces.iter().filter_map(|piece| match piece {
            Piece::Value(name) => Some(name.as_str()),
            Piece::Text(_) => None,
        })
    }

    /// The pieces of plain text between the names.
    pub fn fixed(&self) -> impl Iterator<Item = &str> {
        self.pieces.iter().filter_map(|piece| match piece {
            Piece::Text(text) => Some(text.as_str()),
            Piece::Value(_) => None,
        })
    }

    /// The filled text, or the value itself with its kind when the whole text is one name. Nothing when a name has no value.
    pub fn fill(&self, scope: &Value) -> Result<Option<Value>, TemplateError> {
        if let [Piece::Value(name)] = self.pieces.as_slice() {
            return Ok(look_up(scope, name).cloned());
        }
        let filled = self.fill_text(scope, str::to_owned)?;
        Ok(filled.filter(|text| !text.is_empty()).map(Value::String))
    }

    /// The filled text, with every value going through `encode`. Nothing when a name has no value.
    pub fn fill_text(
        &self,
        scope: &Value,
        encode: impl Fn(&str) -> String,
    ) -> Result<Option<String>, TemplateError> {
        let mut filled = String::new();
        for piece in &self.pieces {
            match piece {
                Piece::Text(text) => filled.push_str(text),
                Piece::Value(name) => {
                    let Some(value) = look_up(scope, name) else {
                        return Ok(None);
                    };
                    let text =
                        text_of(value).ok_or_else(|| TemplateError::NotText(name.clone()))?;
                    filled.push_str(&encode(&text));
                }
            }
            if filled.len() > LONGEST_TEXT {
                return Err(TemplateError::TooLarge);
            }
        }
        Ok(Some(filled))
    }
}

/// Names with dots between them.
fn is_path(text: &str) -> bool {
    let names: Vec<&str> = text.split('.').collect();
    let is_name = |name: &&str| {
        let is_letter = |one: char| one.is_ascii_alphabetic() || one == '_';
        let starts = name.chars().next().is_some_and(is_letter);
        starts
            && name
                .chars()
                .all(|one| is_letter(one) || one.is_ascii_digit())
    };
    names.len() <= DEEPEST && names.iter().all(is_name)
}

/// The value under names with dots between them.
pub(crate) fn look_up<'a>(scope: &'a Value, path: &str) -> Option<&'a Value> {
    let mut names = path.split('.');
    let found = names.try_fold(scope, |current, name| current.as_object()?.get(name))?;
    has_value(found).then_some(found)
}
