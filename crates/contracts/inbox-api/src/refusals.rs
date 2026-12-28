// SPDX-License-Identifier: Apache-2.0
//! The refusals of this contract, each with its one sentence.

use ever_pinler_core::contract::CallError;
use ever_pinler_core::problem::{FieldProblem, Problem};

/// No such conversation in this project.
#[must_use]
pub fn conversation_not_found() -> Problem {
    Problem::not_found("Conversation was not found.")
}

/// The project does not know this person, or not any more. Nobody learns which.
#[must_use]
pub fn unknown_person() -> Problem {
    Problem::not_found("Person was not found.")
}

/// Nobody wrote here yet.
#[must_use]
pub fn nothing_to_answer() -> Problem {
    Problem::conflict(
        "nothing_to_answer",
        "This person has not written here yet, so there is nothing to answer.",
    )
}

/// The last word of the person is that they want no mail any more.
#[must_use]
pub fn never_again() -> Problem {
    Problem::conflict(
        "never_again",
        "This person asked never to hear from you again, so no answer goes out from here. If they send you a mail again, \
         you can answer.",
    )
}

/// Members of a message break their rules, each with a sentence of its own.
#[must_use]
pub fn check_message(errors: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check the message.", errors)
}

/// The key was used for something else before. It is a mistake of the caller, so no person reads it.
#[must_use]
pub fn key_in_use(key: &str) -> CallError {
    CallError::permanent("key_in_use", format!("the key {key} had another content"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_refusal_has_its_code_and_its_status() {
        let refusals = [
            (conversation_not_found(), 404, "not_found"),
            (unknown_person(), 404, "not_found"),
            (nothing_to_answer(), 409, "nothing_to_answer"),
            (never_again(), 409, "never_again"),
            (check_message(Vec::new()), 400, "validation_failed"),
        ];
        for (refusal, status, code) in refusals {
            assert_eq!((refusal.status, refusal.code.as_ref()), (status, code));
        }
        let sentence = never_again().message;
        assert!(!sentence.contains("  "), "one line: {sentence}");
    }
}
