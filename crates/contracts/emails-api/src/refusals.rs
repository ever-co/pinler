// SPDX-License-Identifier: Apache-2.0
//! What the module refuses, with the sentence a person reads.

use ever_pinler_core::problem::{FieldProblem, Problem};

/// No such e-mail in this project.
#[must_use]
pub fn email_not_found() -> Problem {
    Problem::not_found("E-mail was not found.")
}

/// It was stopped, and a stop is for ever.
#[must_use]
pub fn email_stopped() -> Problem {
    let sentence = "This e-mail was stopped. Nobody else gets it.";
    Problem::conflict("email_stopped", sentence)
}

/// The text is none of this e-mail.
#[must_use]
pub fn text_not_in_email() -> Problem {
    let sentence = "This text does not belong to this e-mail. Read it and approve it again.";
    Problem::conflict("text_not_in_email", sentence)
}

/// Members of an e-mail break their rules, each with a sentence of its own.
#[must_use]
pub fn check_email(errors: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check the e-mail.", errors)
}
