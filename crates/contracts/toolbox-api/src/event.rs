// SPDX-License-Identifier: Apache-2.0
//! What the module `toolbox` tells the others.

use ever_pinler_core::name::EventType;
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::run::{RunState, ToolRunId};

/// A run ended. Whoever started it reads what came of it with `read` of [`ToolboxJobs`](crate::ToolboxJobs).
///
/// It can arrive before the answer of `run`, so a module that waits for it knows its run by the key. It is told when the
/// run ends, and a second time in one case: nobody knew the outcome, and the answer of the service came after all. So the
/// state that `read` gives counts, and not the first event. Nobody hears that an ended run was erased. Of one whose person
/// was erased while it went on, [`RunState::Erased`] is how it ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunFinished {
    /// The run.
    pub run_id: ToolRunId,
    /// Its project. A run that a person started on the page of the toolbox has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
    /// The job. A tool that does no job of the catalog has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-public" = "the names of jobs are in the catalog"))]
    pub job: Option<String>,
    /// How it ended.
    pub state: RunState,
    /// Whether its result is about persons.
    pub personal: bool,
}

impl Event for RunFinished {
    const TYPE: EventType = EventType::from_static("toolbox.run.finished.v1");
    const DESCRIPTION: &'static str = "A run of a tool ended, with a result or without one.";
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

    #[test]
    fn the_event_holds_no_input_and_no_result() {
        let declared = EventDecl::of::<RunFinished>();
        assert_eq!(personal_data(&declared), [] as [String; 0]);
        let id = Uuid::nil();
        let mut finished = RunFinished {
            run_id: ToolRunId(id),
            project_id: Some(ProjectId(id)),
            job: Some("company.find".to_owned()),
            state: RunState::Found,
            personal: false,
        };
        let expected = json!({
            "runId": id,
            "projectId": id,
            "job": "company.find",
            "state": "found",
            "personal": false,
        });
        let written = serde_json::to_value(&finished).expect("JSON");
        assert_eq!(written, expected);
        finished.project_id = None;
        finished.job = None;
        let expected = json!({ "runId": id, "state": "found", "personal": false });
        let by_hand = serde_json::to_value(&finished).expect("JSON");
        assert_eq!(by_hand, expected);
        assert_eq!(finished.record(), Some(id));
    }
}
