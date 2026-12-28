// SPDX-License-Identifier: Apache-2.0
//! What the module `agents` tells the others about a run. Each event carries a code, so whoever acts on it does not have to
//! read the run, and no word of a person, of a page or of a model.

use ever_pinler_core::id::{AssistantId, AssistantRunId};
use ever_pinler_core::name::EventType;
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::run::{Ended, Found, WaitsFor};

/// What started a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum StartedBy {
    /// A person, with a click.
    Person,
    /// The days of its assistant.
    Days,
    /// Another module, such as a step of an automation.
    Module,
    /// A program with a key.
    Key,
}

/// A run began to work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunStarted {
    /// The run.
    pub run_id: AssistantRunId,
    /// Its project.
    pub project_id: ProjectId,
    /// The assistant, or nothing for a plan that runs one time without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assistant_id: Option<AssistantId>,
    /// What started it.
    pub started_by: StartedBy,
}

/// A run waits. It is told once each time it begins to wait.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunWaiting {
    /// The run.
    pub run_id: AssistantRunId,
    /// Its project.
    pub project_id: ProjectId,
    /// The assistant, or nothing for a plan that runs one time without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assistant_id: Option<AssistantId>,
    /// What it waits for.
    pub waits_for: WaitsFor,
    /// The number of the step, from 1. Nothing while it waits before the first one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
}

/// A run ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunFinished {
    /// The run.
    pub run_id: AssistantRunId,
    /// Its project.
    pub project_id: ProjectId,
    /// The assistant, or nothing for a plan that runs one time without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assistant_id: Option<AssistantId>,
    /// How it ended.
    pub ended: Ended,
    /// Whether it found what it was asked for.
    pub found: Found,
    /// How many findings it wrote down.
    pub findings: u32,
    /// Whether it is known what it cost. It is not when a price was missing or an answer was lost.
    pub cost_known: bool,
}

impl Event for RunStarted {
    const TYPE: EventType = EventType::from_static("agents.run.started.v1");
    const DESCRIPTION: &'static str = "An assistant began to work on a plan.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.run_id.uuid())
    }
}

impl Event for RunWaiting {
    const TYPE: EventType = EventType::from_static("agents.run.waiting.v1");
    const DESCRIPTION: &'static str = "A run of an assistant waits, with what it waits for.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.run_id.uuid())
    }
}

impl Event for RunFinished {
    const TYPE: EventType = EventType::from_static("agents.run.finished.v1");
    const DESCRIPTION: &'static str = "A run of an assistant ended, with how it ended.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.run_id.uuid())
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_events_api::{EventDecl, personal_data};
    use serde_json::json;

    use super::*;

    const RUN: AssistantRunId = AssistantRunId(Uuid::from_u128(1));
    const PROJECT: ProjectId = ProjectId(Uuid::from_u128(2));
    const ASSISTANT: AssistantId = AssistantId(Uuid::from_u128(3));

    #[test]
    fn the_events_hold_ids_and_codes_and_no_word_of_anybody() {
        let declared = [
            EventDecl::of::<RunStarted>(),
            EventDecl::of::<RunWaiting>(),
            EventDecl::of::<RunFinished>(),
        ];
        for event in declared {
            assert_eq!(personal_data(&event), [] as [String; 0]);
        }
        let started = RunStarted {
            run_id: RUN,
            project_id: PROJECT,
            assistant_id: None,
            started_by: StartedBy::Days,
        };
        let expected = json!({ "runId": RUN, "projectId": PROJECT, "startedBy": "days" });
        assert_eq!(serde_json::to_value(&started).expect("JSON"), expected);
        let waiting = RunWaiting {
            run_id: RUN,
            project_id: PROJECT,
            assistant_id: Some(ASSISTANT),
            waits_for: WaitsFor::Money,
            step: Some(3),
        };
        let expected = json!({
            "runId": RUN, "projectId": PROJECT, "assistantId": ASSISTANT, "waitsFor": "money", "step": 3,
        });
        assert_eq!(serde_json::to_value(&waiting).expect("JSON"), expected);
        let finished = RunFinished {
            run_id: RUN,
            project_id: PROJECT,
            assistant_id: Some(ASSISTANT),
            ended: Ended::NothingFound,
            found: Found::NotSure,
            findings: 0,
            cost_known: false,
        };
        let expected = json!({
            "runId": RUN, "projectId": PROJECT, "assistantId": ASSISTANT, "ended": "nothing-found",
            "found": "not-sure", "findings": 0, "costKnown": false,
        });
        assert_eq!(serde_json::to_value(&finished).expect("JSON"), expected);
        let run = Some(RUN.uuid());
        assert_eq!(
            [started.record(), waiting.record(), finished.record()],
            [run; 3]
        );
    }

    /// The same event with the sentence an assistant wrote, which can name anybody.
    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "camelCase")]
    struct WithAWord {
        run_id: AssistantRunId,
        said: String,
    }

    impl Event for WithAWord {
        const TYPE: EventType = RunFinished::TYPE;
        const DESCRIPTION: &'static str = RunFinished::DESCRIPTION;
        const AUDIENCES: &'static [Audience] = RunFinished::AUDIENCES;

        fn record(&self) -> Option<Uuid> {
            Some(self.run_id.uuid())
        }
    }

    #[test]
    fn a_word_of_a_person_in_an_event_is_refused() {
        let problems = personal_data(&EventDecl::of::<WithAWord>());
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("said"), "{problems:?}");
    }
}
