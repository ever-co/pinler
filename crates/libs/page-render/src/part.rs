// SPDX-License-Identifier: Apache-2.0
//! What a page is made of.

use std::collections::BTreeMap;

use ever_pinler_core::language::Language;
use ever_pinler_form_check::InLanguages;
use ever_pinler_templates_api::Blocks;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The place of the form on its page. A button of a text leads there with `#form`.
pub const FORM_PLACE: &str = "form";

/// The place of the questions on the page.
pub const QUESTIONS_PLACE: &str = "questions";

/// The same text in each language of a form.
pub type InEachLanguage = BTreeMap<Language, Blocks>;

/// One part of a page, from top to bottom.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Part {
    /// A text, with the blocks of the texts of mails.
    Text(InEachLanguage),
    /// The form. It stands on a page once.
    Form,
    /// Questions with their answers, which fold.
    Questions(Vec<Question>),
}

/// A question with its answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Question {
    /// What somebody might ask.
    pub question: InLanguages,
    /// What you say to it.
    pub answer: InEachLanguage,
}

/// The words in this language, or in the first one that has them.
pub(crate) fn in_language<'a, T>(
    words: &'a BTreeMap<Language, T>,
    language: &Language,
) -> Option<&'a T> {
    words.get(language).or_else(|| words.values().next())
}
