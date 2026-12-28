// SPDX-License-Identifier: Apache-2.0
//! What the module `agents` and the other modules need of each other.
//!
//! A module says what an assistant may look at and do in it, as lines a person can read: [`AbilityDecl`]. What can be
//! narrowed, such as "only these mailboxes", it declares as a [`ReachDecl`] and answers which records belong. The module
//! `agents` knows no other module by name.
//!
//! A [`Plan`] is what an assistant does, step by step, before it does it. An [`AssistantPack`] is a ready assistant as a
//! file: its job, its abilities and its plan, and never a yes. [`AssistantRuns`] starts one from another module, such as
//! a step of an automation, and three events say how it goes.
//!
//! With the feature `testing` there is a fake in memory and the suite that the fake and the module both pass.

mod ability;
mod answer_path;
mod event;
mod pack;
mod plan;
mod reach;
mod refusals;
mod run;
mod runs;
mod starts;
#[cfg(feature = "testing")]
pub mod testing;
mod usd;

pub use ability::{
    AbilityDecl, AbilityKind, AbilityTool, Leaves, MAX_ABILITY_TOOLS, NarrowedBy, WORDS_LENGTH,
};
pub use answer_path::{AnswerPath, NoAnswerPath};
pub use event::{RunFinished, RunStarted, RunWaiting, StartedBy};
pub use pack::{
    AssistantPack, JOB_LENGTH, LARGEST_PACK, NAME_LENGTH, PACK_FORMAT, PackMost, PackQuestion,
    ReadBy, SENTENCE_LENGTH,
};
pub use plan::{Keep, MAX_STEPS, MOST_OF_A_STEP, Plan, PlanStep, STEP_LENGTH, StepWork, Whom};
pub use reach::{CHOICE_LENGTH, MAX_CHOICES, ReachAsked, ReachChoice, ReachDecl, ReachTold};
pub use refusals::{
    assistant_not_found, assistant_paused, check_question, key_in_use, plan_not_found,
    price_unknown, run_not_found, starts_no_other, starts_used_up,
};
pub use run::{Ended, Found, RunState, WaitsFor};
pub use runs::{
    AskPlan, AskPrice, AssistantRuns, CHOICES_LENGTH, KEY_LENGTH, MAX_RUN_CHOICES, MAX_RUNS_READ,
    PlanId, PlanShown, QUESTION_LENGTH, ReadRuns, RunPrice, RunRead, RunResult, StartRun,
    StartedRun, StepShown, StopRun, StoppedRun, too_many_runs,
};
pub use starts::{NoStartTime, StartDays, StartTime, Starts};
pub use usd::{NoUsd, Usd};

/// How long a text is, in characters.
fn length(text: &str) -> usize {
    text.chars().count()
}

/// Whether a text is one line with something on it, of so many characters at most.
fn is_line(text: &str, most: usize) -> bool {
    !text.trim().is_empty() && length(text) <= most && !text.contains(char::is_control)
}
