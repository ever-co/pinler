// SPDX-License-Identifier: Apache-2.0
//! The refusals of this contract, each with its one sentence. That nobody said yes to a plan is
//! [`needs_person`](ever_pinler_approvals_api::needs_person), and that it changed after the yes is
//! [`approval_outdated`](ever_pinler_approvals_api::approval_outdated).

use ever_pinler_core::contract::CallError;
use ever_pinler_core::problem::{FieldProblem, Problem};

/// No such assistant in this project.
#[must_use]
pub fn assistant_not_found() -> Problem {
    Problem::not_found("Assistant was not found.")
}

/// No such plan in this project.
#[must_use]
pub fn plan_not_found() -> Problem {
    Problem::not_found("Plan was not found.")
}

/// No such run in this project.
#[must_use]
pub fn run_not_found() -> Problem {
    Problem::not_found("Run was not found.")
}

/// The assistant is paused, and only a person lets it go on.
#[must_use]
pub fn assistant_paused(name: &str) -> Problem {
    let sentence = format!("{name} is paused. Let it go on first.");
    Problem::conflict("assistant_paused", sentence)
}

/// Nobody can follow who pays for what when assistants start each other, so only a person or another module starts one.
#[must_use]
pub fn starts_no_other() -> Problem {
    let sentence = "An assistant starts no other assistant. A person does.";
    Problem::forbidden("needs_person", sentence)
}

/// So many runs of this project were started by other modules today.
#[must_use]
pub fn starts_used_up(most: u32) -> Problem {
    let sentence = format!(
        "This project started {most} runs today, and that is the most for one day. The next one can start tomorrow."
    );
    Problem::conflict("limit_reached", sentence)
}

/// What the model costs is not known, so no limit in money can hold and nothing starts without a person.
#[must_use]
pub fn price_unknown(model: &str) -> Problem {
    let sentence =
        format!("Say what {model} costs, or that it costs nothing. Then this can start by itself.");
    Problem::conflict("price_unknown", sentence)
}

/// What the run is asked breaks its rules, each with a sentence of its own.
#[must_use]
pub fn check_question(errors: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check the question.", errors)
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
    fn every_refusal_has_its_code_its_status_and_its_sentence() {
        let table = [
            (
                assistant_not_found(),
                404,
                "not_found",
                "Assistant was not found.",
            ),
            (plan_not_found(), 404, "not_found", "Plan was not found."),
            (run_not_found(), 404, "not_found", "Run was not found."),
            (
                assistant_paused("Weekly look"),
                409,
                "assistant_paused",
                "Weekly look is paused. Let it go on first.",
            ),
            (
                starts_no_other(),
                403,
                "needs_person",
                "An assistant starts no other assistant. A person does.",
            ),
            (
                starts_used_up(200),
                409,
                "limit_reached",
                "This project started 200 runs today, and that is the most for one day. The next one can start tomorrow.",
            ),
            (
                price_unknown("model-a"),
                409,
                "price_unknown",
                "Say what model-a costs, or that it costs nothing. Then this can start by itself.",
            ),
            (
                check_question(Vec::new()),
                400,
                "validation_failed",
                "Check the question.",
            ),
        ];
        for (problem, status, code, sentence) in table {
            assert_eq!((problem.status, &*problem.code), (status, code));
            assert_eq!(problem.message, sentence);
        }
        assert_eq!(key_in_use("a").code, "key_in_use");
    }
}
