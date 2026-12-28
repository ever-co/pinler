// SPDX-License-Identifier: Apache-2.0
//! Runs of assistants for other modules: a step of an automation starts one and goes on with what it found, the chat and a
//! campaign show a plan.

use std::collections::BTreeSet;

use ever_pinler_approvals_api::Fingerprint;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::CallError;
use ever_pinler_core::id::{AssistantId, AssistantRunId, ContactId};
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::record::{Cause, RecordRef};
use ever_pinler_core::{contract, id_type};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::plan::{PlanStep, problem};
use crate::refusals::check_question;
use crate::run::{Found, RunState, WaitsFor};
use crate::starts::Starts;
use crate::{is_line, length};

/// The longest question to a run, in characters.
pub const QUESTION_LENGTH: usize = 2_000;

/// How many choices a question offers at most.
pub const MAX_RUN_CHOICES: usize = 20;

/// The longest choice of a question, in characters.
pub const CHOICES_LENGTH: usize = 80;

/// The longest key of a start, in characters.
pub const KEY_LENGTH: usize = 200;

/// How many runs one question reads at most.
pub const MAX_RUNS_READ: usize = 100;

id_type!(
    /// One version of a plan.
    PlanId
);

/// What does one run of this assistant cost at most?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskPrice {
    /// The project.
    pub project: ProjectId,
    /// The assistant.
    pub assistant: AssistantId,
}

/// The most one run costs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunPrice {
    /// In millionths of a US dollar. Nothing when a price is not known: then the counts of the run are its only limit.
    pub most_micros: Option<u64>,
}

/// Starts a run of an assistant whose plan has a yes. It waits in a line until there is a place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartRun {
    /// The project.
    pub project: ProjectId,
    /// The assistant.
    pub assistant: AssistantId,
    /// What it is asked, up to [`QUESTION_LENGTH`] characters. It is data for the model and changes neither the plan nor
    /// what the assistant may do.
    pub question: String,
    /// The answers it can choose from. With none it chooses nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    /// The person it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactId>,
    /// Until when the caller waits. A run that is not over by then is stopped.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub until: OffsetDateTime,
    /// The key of the caller for this start. The same key again starts nothing and answers the run of the first time.
    pub key: String,
    /// The record behind it, such as an automation, so that a ring is found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<Cause>,
    /// Who starts it. An assistant starts no other one.
    pub actor: Actor,
}

/// A run that was started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartedRun {
    /// The run.
    pub run: AssistantRunId,
    /// Whether an earlier call with this key started it.
    pub again: bool,
}

/// Which runs to read, at most [`MAX_RUNS_READ`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadRuns {
    /// The project.
    pub project: ProjectId,
    /// The runs.
    pub runs: Vec<AssistantRunId>,
}

/// How a run stands and what came of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RunRead {
    /// The run.
    pub run: AssistantRunId,
    /// The assistant, or nothing for a plan that runs one time without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assistant: Option<AssistantId>,
    /// Where it is.
    pub state: RunState,
    /// What it waits for, while it waits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits_for: Option<WaitsFor>,
    /// What came of it, once it is over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<RunResult>,
    /// What it cost so far, in millionths of a US dollar.
    pub spent_micros: u64,
    /// Whether that is all it cost. It is not known when a price was missing or an answer was lost.
    pub cost_known: bool,
}

/// What came of a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RunResult {
    /// Whether it found what it was asked for. A run that was stopped, failed or came to a limit is not sure.
    pub found: Found,
    /// One of the choices of the question, written as there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<String>,
    /// A number, when the question asks for one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<f64>,
    /// Its answer in words. A model wrote them, so nobody outside gets them before a person has read them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words_of_a_model: Option<String>,
    /// The records it made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub made: Vec<RecordRef>,
}

/// Ends a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StopRun {
    /// The project.
    pub project: ProjectId,
    /// The run.
    pub run: AssistantRunId,
    /// Who stops it.
    pub actor: Actor,
}

/// A run after somebody stopped it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StoppedRun {
    /// How it stands. One that was over before keeps how it ended.
    pub state: RunState,
    /// How many paid questions were already on their way. Nobody can take them back, and their cost counts.
    pub on_their_way: u32,
    /// What those may still cost at most, in millionths of a US dollar. Nothing when it is not known.
    pub may_cost_micros: Option<u64>,
}

/// Which plan to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskPlan {
    /// The project.
    pub project: ProjectId,
    /// The plan.
    pub plan: PlanId,
}

/// A plan as a person reads it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlanShown {
    /// The plan.
    pub plan: PlanId,
    /// The assistant, or nothing for a plan that runs one time without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assistant: Option<AssistantId>,
    /// Which version of the plan of its assistant it is, from 1.
    pub number: u32,
    /// Its steps, in their order.
    pub steps: Vec<StepShown>,
    /// The sentence that says when it is done.
    pub done_when: String,
    /// The most all of it costs, in millionths of a US dollar. Nothing when a price is not known.
    pub most_micros: Option<u64>,
    /// When it starts by itself. Nothing for a plan that a person starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts: Option<Starts>,
    /// The mark of what a yes stands for. The page sends it back with the yes.
    pub mark: Fingerprint,
    /// Whether a person said yes to exactly this.
    pub approved: bool,
}

/// One step of a plan with what it costs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StepShown {
    /// The step.
    pub step: PlanStep,
    /// The most it costs, in millionths of a US dollar. Nothing when a price is not known.
    pub most_micros: Option<u64>,
}

contract! {
    /// Runs of assistants for other modules.
    pub trait AssistantRuns = "agents.runs" @ 1, Service {
        /// What one run costs at most. An approval that covers many runs multiplies it.
        fn price(AskPrice) -> Result<RunPrice, Problem> as "price", resend Safe;
        /// Starts a run. The plan of the assistant needs a yes that covers a start without a person, and its price has to be
        /// known. The same key for another project, assistant, question, choice or person is a mistake:
        /// [`key_in_use`](crate::key_in_use). A run that was stopped or failed keeps its key.
        fn start(in transaction, StartRun) -> Result<StartedRun, Problem> as "start", resend Safe;
        /// How these runs stand, in the order of the question. One that is not there, or belongs to another project, is left
        /// out. More than [`MAX_RUNS_READ`] is a mistake: [`too_many_runs`].
        fn read(ReadRuns) -> Vec<RunRead> as "read", resend Safe;
        /// Ends a run. What was not asked yet is not asked any more, what was made is kept, and the answer says what was
        /// already on its way. A run that is over stays as it ended.
        fn stop(in transaction, StopRun) -> Result<StoppedRun, Problem> as "stop", resend Safe;
        /// A plan with its steps, its mark and the most it costs.
        fn plan(AskPlan) -> Result<PlanShown, Problem> as "plan", resend Safe;
    }
}

/// A mistake of the caller: so many runs in one question.
#[must_use]
pub fn too_many_runs(count: usize) -> CallError {
    CallError::permanent("too_many", format!("{count} runs, at most {MAX_RUNS_READ}"))
}

impl StartRun {
    /// Whether another start asks for the same thing, whatever its key and however long it waits.
    #[must_use]
    pub fn is_the_same(&self, other: &Self) -> bool {
        (self.project, self.assistant, self.contact)
            == (other.project, other.assistant, other.contact)
            && self.question == other.question
            && self.choices == other.choices
    }

    /// Whether the question, its choices and its key follow their rules. Both the module and the fake ask this first.
    pub fn check(&self) -> Result<(), Problem> {
        let mut errors: Vec<FieldProblem> = Vec::new();
        if self.question.trim().is_empty() || length(&self.question) > QUESTION_LENGTH {
            let sentence = format!("Ask something in up to {QUESTION_LENGTH} characters.");
            errors.push(problem("question", sentence));
        }
        let mut seen = BTreeSet::new();
        let fits = |choice: &String| is_line(choice, CHOICES_LENGTH) && seen.insert(choice.clone());
        if self.choices.len() > MAX_RUN_CHOICES || !self.choices.iter().all(fits) {
            let sentence = format!(
                "Give up to {MAX_RUN_CHOICES} different choices of up to {CHOICES_LENGTH} characters each."
            );
            errors.push(problem("choices", sentence));
        }
        if !is_line(&self.key, KEY_LENGTH) {
            let sentence = format!("The key needs 1 to {KEY_LENGTH} characters.");
            errors.push(problem("key", sentence));
        }
        if errors.is_empty() {
            return Ok(());
        }
        Err(check_question(errors))
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use serde_json::json;
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;

    fn start() -> StartRun {
        StartRun {
            project: ProjectId(Uuid::from_u128(1)),
            assistant: AssistantId(Uuid::from_u128(2)),
            question: "Which product do they mean?".to_owned(),
            choices: vec!["Sails".to_owned(), "Ropes".to_owned()],
            contact: None,
            until: datetime!(2026-03-03 09:00 UTC),
            key: "step:7".to_owned(),
            cause: None,
            actor: Actor::LocalOwner,
        }
    }

    #[test]
    fn a_change_works_in_the_transaction_of_the_caller() {
        let operations = <dyn AssistantRuns as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            ("price", Resend::Safe, false),
            ("start", Resend::Safe, true),
            ("read", Resend::Safe, false),
            ("stop", Resend::Safe, true),
            ("plan", Resend::Safe, false),
        ];
        assert_eq!(marks, expected);
        let name = <dyn AssistantRuns as Contract>::CONTRACT.to_string();
        assert_eq!(name, "agents.runs@1");
    }

    #[test]
    fn a_question_has_words_a_key_and_different_choices() {
        assert_eq!(start().check(), Ok(()));
        let without_choices = StartRun {
            choices: Vec::new(),
            ..start()
        };
        assert_eq!(without_choices.check(), Ok(()));
        let table = [
            (
                StartRun {
                    question: " ".to_owned(),
                    ..start()
                },
                "question",
            ),
            (
                StartRun {
                    question: "x".repeat(2_001),
                    ..start()
                },
                "question",
            ),
            (
                StartRun {
                    choices: vec!["Sails".to_owned(), "Sails".to_owned()],
                    ..start()
                },
                "choices",
            ),
            (
                StartRun {
                    choices: vec![String::new()],
                    ..start()
                },
                "choices",
            ),
            (
                StartRun {
                    choices: (0..21).map(|number| number.to_string()).collect(),
                    ..start()
                },
                "choices",
            ),
            (
                StartRun {
                    key: String::new(),
                    ..start()
                },
                "key",
            ),
        ];
        for (wrong, field) in table {
            assert!(!wrong.is_the_same(&start()) || field == "key", "{field}");
            let refused = wrong.check().expect_err("a refusal");
            assert_eq!(refused.code, "validation_failed");
            let fields: Vec<&str> = refused.errors.iter().map(|one| &*one.path).collect();
            assert_eq!(fields, [field]);
        }
    }

    #[test]
    fn the_words_of_a_model_are_called_so() {
        let result = RunResult {
            found: Found::NotSure,
            choice: None,
            number: Some(2.5),
            words_of_a_model: Some("They ask about sails.".to_owned()),
            made: Vec::new(),
        };
        let expected = json!({
            "found": "not-sure", "number": 2.5, "words_of_a_model": "They ask about sails.",
        });
        assert_eq!(serde_json::to_value(&result).expect("JSON"), expected);
    }
}
