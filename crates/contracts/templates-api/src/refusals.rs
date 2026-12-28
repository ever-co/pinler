// SPDX-License-Identifier: Apache-2.0
//! The refusals around a template, each with its one sentence.

use ever_pinler_core::problem::{FieldProblem, Problem};

/// There is no such template or version in this project.
#[must_use]
pub fn template_not_found() -> Problem {
    Problem::not_found("Template was not found.")
}

/// There is no such comparison in this project.
#[must_use]
pub fn comparison_not_found() -> Problem {
    Problem::not_found("Comparison was not found.")
}

/// Nobody said yes to this version, and it is no test to oneself.
#[must_use]
pub fn not_approved() -> Problem {
    let sentence = "This version is not approved yet. Read it and approve it first.";
    Problem::conflict("not_approved", sentence)
}

/// A text of one kind is asked for as another, so it would go out with the wrong footer.
#[must_use]
pub fn other_purpose() -> Problem {
    let sentence = "This text was written for something else. Choose one of the right kind.";
    Problem::conflict("other_purpose", sentence)
}

/// Checks hold the yes. `list` names them, as the page shows them.
#[must_use]
pub fn checks_open(list: &str) -> Problem {
    Problem::conflict("checks_open", format!("Fix these first: {list}"))
}

/// The text cannot be saved. Each place that is wrong has a sentence of its own.
#[must_use]
pub fn check_template(errors: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check the template.", errors)
}

/// What stands beside a place that names a field nobody knows.
#[must_use]
pub fn unknown_field(field: &str) -> String {
    format!("names a field that does not exist: {field}")
}

/// With the values of one person the text is longer than a message may be.
#[must_use]
pub fn message_too_long() -> Problem {
    let sentence =
        "This text is too long with the values of this person. Shorten it or leave the person out.";
    Problem::conflict("message_too_long", sentence)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_refusal_has_its_status_its_code_and_its_sentence() {
        let table = [
            (
                template_not_found(),
                404,
                "not_found",
                "Template was not found.",
            ),
            (
                comparison_not_found(),
                404,
                "not_found",
                "Comparison was not found.",
            ),
            (
                not_approved(),
                409,
                "not_approved",
                "This version is not approved yet. Read it and approve it first.",
            ),
            (
                other_purpose(),
                409,
                "other_purpose",
                "This text was written for something else. Choose one of the right kind.",
            ),
            (
                checks_open("a link that does not answer"),
                409,
                "checks_open",
                "Fix these first: a link that does not answer",
            ),
            (
                message_too_long(),
                409,
                "message_too_long",
                "This text is too long with the values of this person. Shorten it or leave the person out.",
            ),
            (
                check_template(Vec::new()),
                400,
                "validation_failed",
                "Check the template.",
            ),
        ];
        for (problem, status, code, sentence) in table {
            assert_eq!(problem.status, status, "{code}");
            assert_eq!(&*problem.code, code);
            assert_eq!(&*problem.message, sentence);
        }
    }
}
