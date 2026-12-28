// SPDX-License-Identifier: Apache-2.0
//! What a person reads when a job does not start. The operations of the module say the same.

use std::collections::BTreeSet;

use ever_pinler_core::contract::CallError;
use ever_pinler_core::problem::{FieldProblem, Problem};

/// No job has this name.
#[must_use]
pub fn job_not_found() -> Problem {
    Problem::not_found("Job was not found.")
}

/// The job is about persons, and no owner turned that on.
#[must_use]
pub fn people_search_off() -> Problem {
    let sentence =
        "People search is off in this workspace. An owner turns it on once and names its purpose.";
    Problem::conflict("people_search_off", sentence)
}

/// The input is not what the job takes.
#[must_use]
pub fn check_input(errors: Vec<FieldProblem>) -> Problem {
    Problem::invalid("Check the input of the job.", errors)
}

/// The names among these that the job does not give, or nothing when it gives them all. Each is a mistake in
/// [`StartRun::leave_out`](crate::StartRun::leave_out).
#[must_use]
pub fn check_leave_out(
    leave_out: &BTreeSet<String>,
    is_given: impl Fn(&str) -> bool,
) -> Option<Problem> {
    let unknown = leave_out.iter().filter(|name| !is_given(name.as_str()));
    let errors: Vec<FieldProblem> = unknown
        .map(|name| FieldProblem {
            path: format!("leave_out.{name}"),
            message: "is not known here".to_owned(),
        })
        .collect();
    (!errors.is_empty()).then(|| check_input(errors))
}

/// No tool is connected that takes this input, or none for the highest price.
#[must_use]
pub fn no_tool() -> Problem {
    let sentence = "No tool of this job can run with this input and price yet: connect a service that does it.";
    Problem::conflict("no_tool", sentence)
}

/// Whose budget it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetOf {
    /// That of the whole workspace.
    Workspace,
    /// That of the key that starts the run.
    Key,
}

/// The time a budget is for, in UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetSpan {
    /// The day.
    Today,
    /// The month.
    ThisMonth,
}

/// The run could cost more than is left. What runs that go on may still cost is counted as spent.
#[must_use]
pub fn over_budget(of: BudgetOf, span: BudgetSpan) -> Problem {
    let whose = match of {
        BudgetOf::Workspace => "the workspace",
        BudgetOf::Key => "this key",
    };
    let when = match span {
        BudgetSpan::Today => "today",
        BudgetSpan::ThisMonth => "this month",
    };
    let sentence = format!("This run could pass the budget of {whose} for {when}.");
    Problem::conflict("over_budget", sentence)
}

/// There is a budget, and nobody knows what the run costs.
#[must_use]
pub fn price_unknown() -> Problem {
    let sentence = "The price of this run is not known, so it cannot be held to the budget.";
    Problem::conflict("price_unknown", sentence)
}

/// The key was used for another project, job or input before. It is a mistake of the caller, so no person reads it.
#[must_use]
pub fn key_in_use(key: &str) -> CallError {
    CallError::permanent("key_in_use", format!("the key {key} had another input"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_refusal_has_its_code_and_its_status() {
        let over = |of, span| (over_budget(of, span), 409, "over_budget");
        let refusals = [
            (job_not_found(), 404, "not_found"),
            (people_search_off(), 409, "people_search_off"),
            (check_input(Vec::new()), 400, "validation_failed"),
            (no_tool(), 409, "no_tool"),
            over(BudgetOf::Workspace, BudgetSpan::Today),
            over(BudgetOf::Key, BudgetSpan::ThisMonth),
            (price_unknown(), 409, "price_unknown"),
        ];
        for (problem, status, code) in &refusals {
            assert_eq!((problem.status, &*problem.code), (*status, *code));
        }
        let sentences = [4, 5].map(|at: usize| refusals[at].0.message.clone());
        let expected = [
            "This run could pass the budget of the workspace for today.",
            "This run could pass the budget of this key for this month.",
        ];
        assert_eq!(sentences, expected);
        assert_eq!(key_in_use("a").code, "key_in_use");
    }
}
