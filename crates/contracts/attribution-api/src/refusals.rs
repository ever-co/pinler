// SPDX-License-Identifier: Apache-2.0
//! The refusals of this contract, each with its one sentence.

use ever_pinler_core::problem::Problem;

use crate::measure::NotMeasured;

/// No such goal in this project. Nobody learns whether another project or workspace has it.
#[must_use]
pub fn goal_not_found() -> Problem {
    Problem::not_found("Goal was not found.")
}

/// Nobody named a goal, and the project has none that is its own.
#[must_use]
pub fn no_project_goal() -> Problem {
    Problem::conflict(
        "no_project_goal",
        "This project has no goal yet. Say first what you want to happen.",
    )
}

/// Nobody counts this goal, or not in a way that answers the question. It says why, so that no page shows a 0.
#[must_use]
pub fn not_measured(why: &NotMeasured) -> Problem {
    Problem::conflict("not_measured", format!("Not measured: {}.", why.words))
}

/// The people of a comparison were fixed too long ago, so nobody can count them any more.
#[must_use]
pub fn people_not_kept() -> Problem {
    Problem::conflict(
        "people_not_kept",
        "The people of this comparison are not kept any more, so it cannot be counted again.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::Because;

    #[test]
    fn every_refusal_has_its_code_and_its_status() {
        let why = NotMeasured {
            because: Because::NotConnected,
            words: "no analytics account is connected".to_owned(),
        };
        let silent = not_measured(&why);
        assert_eq!(
            silent.message,
            "Not measured: no analytics account is connected."
        );
        let refusals = [
            (silent, 409, "not_measured"),
            (goal_not_found(), 404, "not_found"),
            (no_project_goal(), 409, "no_project_goal"),
            (people_not_kept(), 409, "people_not_kept"),
        ];
        for (refusal, status, code) in refusals {
            assert_eq!((refusal.status, refusal.code.as_ref()), (status, code));
        }
    }
}
