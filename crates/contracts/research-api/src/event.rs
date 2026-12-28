// SPDX-License-Identifier: Apache-2.0
//! The event of a run that came to its end, `research.run.finished.v1`.

use ever_pinler_core::name::EventType;
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_data_api::RunId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Finish {
    /// Its findings are stored.
    Completed,
    /// It ended without findings, with a sentence.
    Failed,
}

/// A run came to its end, whichever way: success, failure, a run left behind, a record of Pinler, a run of the demo. It
/// is sent in the transaction that stores the final state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunFinished {
    /// The run.
    pub run_id: RunId,
    /// Its project.
    pub project_id: ProjectId,
    /// How it ended.
    pub status: Finish,
    /// Its operation.
    #[schemars(extend("x-public" = "the name of an operation is written in the code of a plugin"))]
    pub capability: String,
    /// When it ended.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub completed_at: OffsetDateTime,
    /// The kind of alert a record of Pinler may raise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(extend("x-public" = "the kind of an alert is written in the code of a module"))]
    pub trigger: Option<String>,
}

impl Event for RunFinished {
    const TYPE: EventType = EventType::from_static("research.run.finished.v1");
    const DESCRIPTION: &'static str =
        "A research run came to its end: its findings are stored, or it failed.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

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
    fn the_event_holds_nothing_about_a_person() {
        let event = EventDecl::of::<RunFinished>();
        assert_eq!(personal_data(&event), Vec::<String>::new());
        assert_eq!(event.event_type.as_str(), "research.run.finished.v1");
    }

    #[test]
    fn the_event_keeps_the_form_of_the_plan() {
        let finished = RunFinished {
            run_id: RunId(Uuid::nil()),
            project_id: ProjectId(Uuid::max()),
            status: Finish::Completed,
            capability: "listing-check".to_owned(),
            completed_at: OffsetDateTime::UNIX_EPOCH,
            trigger: Some("listing-removed".to_owned()),
        };
        let written = serde_json::to_value(&finished).expect("an event");
        let expected = json!({
            "runId": "00000000-0000-0000-0000-000000000000",
            "projectId": "ffffffff-ffff-ffff-ffff-ffffffffffff",
            "status": "completed",
            "capability": "listing-check",
            "completedAt": "1970-01-01T00:00:00Z",
            "trigger": "listing-removed",
        });
        assert_eq!(written, expected);
        assert_eq!(finished.record(), Some(Uuid::nil()));
    }
}
