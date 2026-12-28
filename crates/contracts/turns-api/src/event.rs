// SPDX-License-Identifier: Apache-2.0
//! What the module `turns` tells the others.

use ever_pinler_core::name::{EventType, TurnKind};
use ever_pinler_core::record::RecordRef;
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::turn::{HowClosed, TurnId};

/// A row that waited was closed. The module that opened it decides what that means for its record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TurnClosed {
    /// The row.
    pub turn_id: TurnId,
    /// Its project.
    pub project_id: ProjectId,
    /// Its kind.
    #[schemars(with = "String", extend("x-public" = "the kinds of rows are names in the code"))]
    pub kind: TurnKind,
    /// What it was about.
    pub record: RecordRef,
    /// How it ended.
    pub how: HowClosed,
}

impl Event for TurnClosed {
    const TYPE: EventType = EventType::from_static("turns.turn.closed.v1");
    const DESCRIPTION: &'static str =
        "A row in \"Your turn\" was decided, put away or is no longer needed.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.turn_id.uuid())
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::{ModuleId, RecordKind};
    use ever_pinler_events_api::{EventDecl, personal_data};
    use serde_json::json;

    use super::*;

    #[test]
    fn the_event_holds_ids_and_states() {
        let declared = EventDecl::of::<TurnClosed>();
        assert_eq!(personal_data(&declared), [] as [String; 0]);
        let id = Uuid::nil();
        let closed = TurnClosed {
            turn_id: TurnId(id),
            project_id: ProjectId(id),
            kind: TurnKind::from_static("research.advice"),
            record: RecordRef::new(
                ModuleId::from_static("research"),
                RecordKind::from_static("action"),
                id,
            ),
            how: HowClosed::NotNeeded,
        };
        let expected = json!({
            "turnId": id,
            "projectId": id,
            "kind": "research.advice",
            "record": { "module": "research", "kind": "action", "id": id },
            "how": "not-needed",
        });
        assert_eq!(serde_json::to_value(&closed).expect("JSON"), expected);
        assert_eq!(closed.record(), Some(id));
    }
}
