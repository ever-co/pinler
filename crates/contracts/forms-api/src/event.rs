// SPDX-License-Identifier: Apache-2.0
//! What the module `forms` tells the others. Never a word somebody typed.

use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::{EventType, RecordKind};
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_receivers_api::OutsideEventDecl;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::answer::FormAnswerId;
use crate::form::FormId;

/// Somebody filled in a form. It comes once for an answer, after everything the form does with one is done, and never for a
/// test or for what looks like spam. An answer that somebody takes out of the spam is told then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FormAnswered {
    /// The project.
    pub project_id: ProjectId,
    /// The form.
    pub form_id: FormId,
    /// The version it was sent for.
    pub version: u32,
    /// The answer.
    pub answer_id: FormAnswerId,
    /// The person, when the answer names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_id: Option<ContactId>,
}

impl Event for FormAnswered {
    const TYPE: EventType = EventType::from_static("forms.form.answered.v1");
    const DESCRIPTION: &'static str = "Somebody filled in a form.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp, Audience::Webhooks];

    fn record(&self) -> Option<Uuid> {
        Some(self.answer_id.uuid())
    }
}

/// An answer that was told does not count any more: it is spam after all, or somebody deleted it. One that is deleted
/// because it is old goes on counting, so nobody is told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnswerWithdrawn {
    /// The project.
    pub project_id: ProjectId,
    /// The form.
    pub form_id: FormId,
    /// The answer.
    pub answer_id: FormAnswerId,
}

impl Event for AnswerWithdrawn {
    const TYPE: EventType = EventType::from_static("forms.answer.withdrawn.v1");
    const DESCRIPTION: &'static str = "An answer turned out to be spam, or somebody deleted it.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.answer_id.uuid())
    }
}

/// How these events read at a receiver of the workspace.
#[must_use]
pub fn outside_events() -> Vec<OutsideEventDecl> {
    let answered = FormAnswered {
        project_id: ProjectId(made_up(0x02)),
        form_id: FormId(made_up(0x10)),
        version: 3,
        answer_id: FormAnswerId(made_up(0x11)),
        contact_id: Some(ContactId(made_up(0x01))),
    };
    let answer = RecordKind::from_static("answer");
    let said = OutsideEventDecl::of(&answered, answer, "Somebody filled in a form.");
    vec![said.read_at("/v1/projects/{project}/forms/{form}/answers/{record}")]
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

    const ID: Uuid = Uuid::nil();

    #[test]
    fn no_event_holds_anything_about_a_person_but_ids() {
        for declared in [
            EventDecl::of::<FormAnswered>(),
            EventDecl::of::<AnswerWithdrawn>(),
        ] {
            assert_eq!(personal_data(&declared), [] as [String; 0]);
        }
    }

    #[test]
    fn an_answer_reads_outside_as_the_table_says() {
        let declared = [
            EventDecl::of::<FormAnswered>(),
            EventDecl::of::<AnswerWithdrawn>(),
        ];
        let said = outside_events();
        assert_eq!(outside_problems(&declared, &said), [] as [String; 0]);
        assert_eq!(differences_from_table(&said), [] as [String; 0]);
        for one in said {
            assert_eq!(one.problems(), [] as [String; 0], "{}", one.outside);
        }
    }

    #[test]
    fn the_events_say_which_answer_it_is() {
        let answered = FormAnswered {
            project_id: ProjectId(ID),
            form_id: FormId(ID),
            version: 3,
            answer_id: FormAnswerId(ID),
            contact_id: Some(ContactId(ID)),
        };
        let expected =
            json!({ "projectId": ID, "formId": ID, "version": 3, "answerId": ID, "contactId": ID });
        assert_eq!(serde_json::to_value(&answered).expect("JSON"), expected);
        assert_eq!(answered.record(), Some(ID));
        let nobody = FormAnswered {
            contact_id: None,
            ..answered
        };
        let expected = json!({ "projectId": ID, "formId": ID, "version": 3, "answerId": ID });
        assert_eq!(serde_json::to_value(&nobody).expect("JSON"), expected);

        let withdrawn = AnswerWithdrawn {
            project_id: ProjectId(ID),
            form_id: FormId(ID),
            answer_id: FormAnswerId(ID),
        };
        let expected = json!({ "projectId": ID, "formId": ID, "answerId": ID });
        assert_eq!(serde_json::to_value(&withdrawn).expect("JSON"), expected);
        assert_eq!(withdrawn.record(), Some(ID));
    }
}
