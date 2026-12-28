// SPDX-License-Identifier: Apache-2.0
//! A value that was taken.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::amount::Amount;
use crate::field::ChoiceId;

/// What somebody answered in one field, as it is kept and as a program reads it: a text, a number, yes or no, or the names
/// of the choices. What kind it is says the field of the version it was sent for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Value {
    /// A tick, set or not.
    Tick(bool),
    /// A number.
    Number(Amount),
    /// The choices that were taken, in the order of the field.
    Several(Vec<ChoiceId>),
    /// A text. A day is `2027-03-04`, a country is `DE`, one choice is its name.
    Text(String),
}

impl Value {
    /// The text, when it is one.
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    /// Whether it is a tick that is set.
    #[must_use]
    pub const fn is_yes(&self) -> bool {
        matches!(self, Self::Tick(true))
    }

    /// Whether this choice was taken.
    #[must_use]
    pub fn has(&self, choice: &ChoiceId) -> bool {
        match self {
            Self::Text(text) => text == choice.as_str(),
            Self::Several(taken) => taken.contains(choice),
            _ => false,
        }
    }

    /// How many bytes it takes.
    pub(crate) fn bytes(&self) -> usize {
        match self {
            Self::Text(text) => text.len(),
            Self::Several(taken) => taken.iter().map(|one| one.as_str().len() + 3).sum(),
            Self::Tick(_) | Self::Number(_) => 16,
        }
    }
}
