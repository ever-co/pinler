// SPDX-License-Identifier: Apache-2.0
//! What starts and steps have in common: their words, and an answer to another question than the one that was asked.

use ever_pinler_core::contract::CallError;
use ever_pinler_core::name::DeclName;

/// The longest words of a start or a step in the list, in characters.
pub const WORDS_LENGTH: usize = 120;

/// What is wrong with the words, or nothing.
pub(crate) fn problem_of_words(words: &str) -> Option<String> {
    let length = words.chars().count();
    let fits = !words.trim().is_empty() && length <= WORDS_LENGTH;
    (!fits).then(|| format!("its words need 1 to {WORDS_LENGTH} characters"))
}

/// A mistake in the code of the module that declared this.
pub(crate) fn mistake(
    code: &'static str,
    name: &DeclName,
    what: impl std::fmt::Display,
) -> CallError {
    CallError::permanent(code, format!("{name}: {what}"))
}

/// The answer belongs to another question.
pub(crate) fn wrong_answer(name: &DeclName) -> CallError {
    mistake("wrong_answer", name, "it answers another question")
}
