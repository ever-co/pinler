// SPDX-License-Identifier: Apache-2.0
//! What the module `automation` refuses, with the sentence a person reads.

use ever_pinler_core::contract::CallError;
use ever_pinler_core::problem::{FieldProblem, Problem};

/// The project has no such automation.
#[must_use]
pub fn automation_not_found() -> Problem {
    Problem::not_found("Automation was not found.")
}

/// Nobody comes into an automation that is off, held or stopped.
#[must_use]
pub fn not_running() -> Problem {
    Problem::conflict("not_running", "This automation is off.")
}

/// Something has to be done before an automation can start, each at its place.
#[must_use]
pub fn check_automation(missing: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check the automation.", missing)
}

/// A series starts once, and what runs is never changed.
#[must_use]
pub fn already_started() -> Problem {
    Problem::conflict(
        "already_started",
        "This series started already. Make a copy to change it.",
    )
}

/// The automation has no such step.
#[must_use]
pub fn step_not_found() -> Problem {
    Problem::not_found("Step was not found.")
}

/// A mistake of the caller: there is no such time zone.
#[must_use]
pub fn wrong_time_zone(name: &str) -> CallError {
    let log = format!("there is no time zone {name}");
    CallError::permanent("wrong_time_zone", log)
}

/// A mistake of the caller: the key let somebody else in, or into something else.
#[must_use]
pub fn key_in_use(key: &str) -> CallError {
    let log = format!("the key {key} let somebody else in, or into another automation");
    CallError::permanent("key_in_use", log)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_refusal_has_its_code_and_its_sentence() {
        let table = [
            (
                automation_not_found(),
                404,
                "not_found",
                "Automation was not found.",
            ),
            (not_running(), 409, "not_running", "This automation is off."),
            (
                check_automation(Vec::new()),
                400,
                "validation_failed",
                "Check the automation.",
            ),
            (
                already_started(),
                409,
                "already_started",
                "This series started already. Make a copy to change it.",
            ),
            (step_not_found(), 404, "not_found", "Step was not found."),
        ];
        for (problem, status, code, sentence) in table {
            assert_eq!((problem.status, &*problem.code), (status, code));
            assert_eq!(problem.message, sentence);
        }
    }
}
