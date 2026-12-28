// SPDX-License-Identifier: Apache-2.0
//! What the module `attribution` tells the others and the receivers of a workspace. Never an amount, a word of a person or
//! the number a result has in the system of the customer.

use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::{EventType, RecordKind};
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_receivers_api::OutsideEventDecl;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::goal::{GoalId, ResultId};

/// From where it is known that a result happened.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Via {
    /// Somebody confirmed a sign-up.
    SignUp,
    /// Somebody filled in a form.
    Form,
    /// The server of the customer said so.
    Event,
    /// Somebody bought: their outcome became "won".
    Won,
    /// A payment service said so.
    Payment,
    /// A person typed it in.
    Hand,
}

/// A goal was reached once more. It is told as soon as the result is there, before anybody looked up how the person came.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConversionRecorded {
    /// The project.
    pub project_id: ProjectId,
    /// The goal.
    pub goal_id: GoalId,
    /// The result.
    pub result_id: ResultId,
    /// The person, when the project knows them and they may be connected with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_id: Option<ContactId>,
    /// From where it is known.
    pub via: Via,
}

impl Event for ConversionRecorded {
    const TYPE: EventType = EventType::from_static("attribution.conversion.recorded.v1");
    const DESCRIPTION: &'static str = "A goal of a project was reached once more.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp, Audience::Webhooks];

    fn record(&self) -> Option<Uuid> {
        Some(self.result_id.uuid())
    }
}

/// A result does not count any more: money was given back, it was a test, or it was a mistake.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConversionTakenBack {
    /// The project.
    pub project_id: ProjectId,
    /// The goal.
    pub goal_id: GoalId,
    /// The result.
    pub result_id: ResultId,
    /// The person, when the project knows them and they may be connected with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_id: Option<ContactId>,
    /// From where the result was known.
    pub via: Via,
}

impl Event for ConversionTakenBack {
    const TYPE: EventType = EventType::from_static("attribution.conversion.taken-back.v1");
    const DESCRIPTION: &'static str = "A result does not count any more.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp, Audience::Webhooks];

    fn record(&self) -> Option<Uuid> {
        Some(self.result_id.uuid())
    }
}

/// Where a result can be read.
const RESULT: &str = "/v1/projects/{project}/results/list/{record}";

/// How these events read at a receiver of the workspace.
#[must_use]
pub fn outside_events() -> Vec<OutsideEventDecl> {
    let recorded = ConversionRecorded {
        project_id: ProjectId(made_up(0x02)),
        goal_id: GoalId(made_up(0x12)),
        result_id: ResultId(made_up(0x13)),
        contact_id: Some(ContactId(made_up(0x01))),
        via: Via::Payment,
    };
    let taken_back = ConversionTakenBack {
        project_id: recorded.project_id,
        goal_id: recorded.goal_id,
        result_id: recorded.result_id,
        contact_id: recorded.contact_id,
        via: recorded.via,
    };
    let result = || RecordKind::from_static("result");
    let reached = "Somebody reached a goal: signed up, bought, or what else you count.";
    let back = "A result does not count any more, for example after a refund.";
    vec![
        OutsideEventDecl::of(&recorded, result(), reached).read_at(RESULT),
        OutsideEventDecl::of(&taken_back, result(), back).read_at(RESULT),
    ]
}

/// The id of a made-up record.
const fn made_up(number: u128) -> Uuid {
    Uuid::from_u128(0x0193_a000_0000_7000_8000_0000_0000_0000 + number)
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::declaration::Declaration as _;
    use ever_pinler_events_api::{EventDecl, personal_data};
    use ever_pinler_receivers_api::outside_problems;
    use ever_pinler_receivers_api::testing::differences_from_table;
    use serde_json::json;

    use super::*;

    const ID: Uuid = Uuid::from_u128(5);

    #[test]
    fn no_event_holds_anything_about_a_person_but_ids() {
        for declared in [
            EventDecl::of::<ConversionRecorded>(),
            EventDecl::of::<ConversionTakenBack>(),
        ] {
            assert_eq!(personal_data(&declared), [] as [String; 0]);
        }
    }

    #[test]
    fn both_events_read_outside_as_the_table_says() {
        let declared = [
            EventDecl::of::<ConversionRecorded>(),
            EventDecl::of::<ConversionTakenBack>(),
        ];
        let said = outside_events();
        assert_eq!(outside_problems(&declared, &said), [] as [String; 0]);
        assert_eq!(differences_from_table(&said), [] as [String; 0]);
        for one in said {
            assert_eq!(one.problems(), [] as [String; 0], "{}", one.outside);
        }
    }

    #[test]
    fn an_event_says_which_goal_and_how_it_is_known() {
        let recorded = ConversionRecorded {
            project_id: ProjectId(Uuid::from_u128(1)),
            goal_id: GoalId(Uuid::from_u128(2)),
            result_id: ResultId(ID),
            contact_id: Some(ContactId(Uuid::from_u128(3))),
            via: Via::SignUp,
        };
        let written = json!({
            "projectId": Uuid::from_u128(1), "goalId": Uuid::from_u128(2), "resultId": ID,
            "contactId": Uuid::from_u128(3), "via": "sign-up",
        });
        assert_eq!(serde_json::to_value(&recorded).expect("JSON"), written);
        assert_eq!(recorded.record(), Some(ID));
        let back = ConversionTakenBack {
            project_id: recorded.project_id,
            goal_id: recorded.goal_id,
            result_id: recorded.result_id,
            contact_id: None,
            via: Via::Payment,
        };
        let written = serde_json::to_value(&back).expect("JSON");
        assert_eq!(
            (written["via"].as_str(), written.get("contactId")),
            (Some("payment"), None)
        );
        assert_eq!(back.record(), Some(ID));
    }
}
