// SPDX-License-Identifier: Apache-2.0
//! The refusals of this contract, each with its one sentence.

use ever_pinler_core::problem::{FieldProblem, Problem};

/// The law or the person asked for it, so it stays.
#[must_use]
pub fn never_lifted() -> Problem {
    let sentence = "This one stays. The law or the person asked for it.";
    Problem::conflict("never_lifted", sentence)
}

/// Only the person can take it back.
#[must_use]
pub fn person_lifts() -> Problem {
    let sentence = "Only this person can lift it, by joining again.";
    Problem::conflict("person_lifts", sentence)
}

/// Whoever asks is no owner, or a program.
#[must_use]
pub fn only_an_owner_lifts() -> Problem {
    Problem::forbidden("forbidden", "Only an owner lifts this, in person.")
}

/// An owner gave no reason, or one that says nothing.
#[must_use]
pub fn say_why() -> Problem {
    let why = FieldProblem {
        path: "why".to_owned(),
        message: "must have 10 to 500 characters".to_owned(),
    };
    let sentence = "Say why this person may be written to again.";
    Problem::invalid(sentence, vec![why])
}

/// No such entry in this project or this workspace.
#[must_use]
pub fn entry_not_found() -> Problem {
    Problem::not_found("Entry was not found.")
}

/// Members of an entry break their rules, each with a sentence of its own.
#[must_use]
pub fn wrong_entry(errors: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check the entry.", errors)
}

/// Members of a message break their rules, each with a sentence of its own.
#[must_use]
pub fn check_message(errors: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check the message.", errors)
}

/// The text, the sender or the person is not what somebody said yes to.
#[must_use]
pub fn not_approved() -> Problem {
    let sentence = "Nobody approved exactly this. Read it and approve it first.";
    Problem::conflict("not_approved", sentence)
}

/// The key belongs to a message that says something else, or goes to somebody else.
#[must_use]
pub fn key_in_use() -> Problem {
    let sentence = "This message was already prepared with another text.";
    Problem::conflict("key_in_use", sentence)
}

/// Marketing has to say who sends it from where, and how to end it.
#[must_use]
pub fn footer_missing() -> Problem {
    let sentence =
        "This e-mail needs the postal address of the sender and a way to leave the list.";
    Problem::conflict("footer_missing", sentence)
}

/// A yes to letters asks for more a day than one sender writes.
#[must_use]
pub fn pace_too_high(most: u32) -> Problem {
    let sentence =
        format!("One sender writes at most {most} letters a day. Choose {most} or fewer.");
    Problem::conflict("pace_too_high", sentence)
}

/// More messages wait in this workspace than it may have.
#[must_use]
pub fn too_many_waiting() -> Problem {
    let sentence = "200,000 messages already wait here. Let some go out first.";
    Problem::conflict("too_many_waiting", sentence)
}

/// The person got a letter about this and one reminder.
#[must_use]
pub fn reminded_already() -> Problem {
    let sentence = "This person was reminded once. A letter gets one reminder.";
    Problem::conflict("reminded_already", sentence)
}

/// No such sender in this project.
#[must_use]
pub fn sender_not_found() -> Problem {
    Problem::not_found("Sender was not found.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_refusal_has_its_code_and_its_status() {
        let refusals = [
            (never_lifted(), 409, "never_lifted"),
            (person_lifts(), 409, "person_lifts"),
            (only_an_owner_lifts(), 403, "forbidden"),
            (say_why(), 400, "validation_failed"),
            (entry_not_found(), 404, "not_found"),
            (wrong_entry(Vec::new()), 400, "validation_failed"),
            (check_message(Vec::new()), 400, "validation_failed"),
            (not_approved(), 409, "not_approved"),
            (key_in_use(), 409, "key_in_use"),
            (footer_missing(), 409, "footer_missing"),
            (pace_too_high(20), 409, "pace_too_high"),
            (too_many_waiting(), 409, "too_many_waiting"),
            (reminded_already(), 409, "reminded_already"),
            (sender_not_found(), 404, "not_found"),
        ];
        for (refusal, status, code) in refusals {
            assert_eq!((refusal.status, refusal.code.as_ref()), (status, code));
        }
    }
}
