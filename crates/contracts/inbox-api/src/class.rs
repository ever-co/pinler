// SPDX-License-Identifier: Apache-2.0
//! What somebody wants who answered.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The class of an answer. Rules find it first, then a model, and a person can correct it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum AnswerClass {
    /// They would like to know more.
    Interested,
    /// Not now, perhaps later.
    NotNow,
    /// They do not want it.
    NotInterested,
    /// They want no mail any more. The module writes it on the list "do not write" in the same transaction.
    NeverAgain,
    /// They are away. An automatic answer says so, or somebody wrote it.
    Away,
    /// Somebody else is the one to ask.
    WrongPerson,
    /// They ask something.
    Question,
    /// Something else.
    Other,
}

impl AnswerClass {
    /// Every one of them.
    pub const ALL: [Self; 8] = [
        Self::Interested,
        Self::NotNow,
        Self::NotInterested,
        Self::NeverAgain,
        Self::Away,
        Self::WrongPerson,
        Self::Question,
        Self::Other,
    ];
}

/// How an answer was sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Sorted {
    /// The class.
    pub class: AnswerClass,
    /// Whether a clear word or a person says so. Without that it is the best guess, and figures count the answer as not
    /// sorted. A "never again" counts as one before anybody is sure: silence for a day is the smaller mistake.
    pub sure: bool,
}

impl Sorted {
    /// Whether nobody may write back after it.
    #[must_use]
    pub const fn ends_the_right_to_reply(&self) -> bool {
        matches!(self.class, AnswerClass::NeverAgain)
    }
}
