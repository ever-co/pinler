// SPDX-License-Identifier: Apache-2.0
//! The refusals of this contract, each with its one sentence.

use ever_pinler_core::contract::CallError;
use ever_pinler_core::problem::Problem;

/// No such form in this project.
#[must_use]
pub fn form_not_found() -> Problem {
    Problem::not_found("Form was not found.")
}

/// Refuses a call that names more than one call answers. It is a mistake of the caller, so no person reads it.
pub fn at_most(count: usize, most: usize) -> Result<(), CallError> {
    if count <= most {
        return Ok(());
    }
    let log = format!("{count} in one call, at most {most} are answered");
    Err(CallError::permanent("too_many", log))
}
