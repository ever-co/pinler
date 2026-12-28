// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `toolbox`, `toolbox.jobs@1`: find and enrich through the tools of a workspace, with
//! the same budgets, the same switch for people and the same history as a person who runs a tool on the page.
//!
//! A job says what is wanted, such as `company.find`, and never which tool. A run has a key, so whoever lost an answer
//! asks again with the same key and pays nothing twice.
//!
//! With the feature `testing` there is a fake that reads its jobs from a file, and the suite that the fake and the module
//! both pass.

mod event;
mod jobs;
mod refusals;
mod run;
#[cfg(feature = "testing")]
pub mod testing;

pub use event::RunFinished;
pub use jobs::{
    AskPrice, JobPrice, KEY_LENGTH, MAX_READ, PeopleSearch, ReadRuns, StartRun, ToolboxJobs,
};
pub use refusals::{
    BudgetOf, BudgetSpan, check_input, check_leave_out, job_not_found, key_in_use, no_tool,
    over_budget, people_search_off, price_unknown,
};
pub use run::{JobRun, RunFailure, RunState, ToolRunId, ToolUsed, without_fields};
