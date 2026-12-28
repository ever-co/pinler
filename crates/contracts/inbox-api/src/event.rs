// SPDX-License-Identifier: Apache-2.0
//! What the module `inbox` tells the others. Never a text, a name, an address or a subject.

use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::EventType;
use ever_pinler_core::record::RecordRef;
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::class::AnswerClass;
use crate::conversation::ConversationId;
use crate::message::ThreadMessageId;
use crate::sent::SentMessageId;

/// An answer came in. It is told before it is sorted, because what waits for this person has to stop at once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnswerReceived {
    /// The conversation.
    pub conversation_id: ConversationId,
    /// The message.
    pub message_id: ThreadMessageId,
    /// Its project.
    pub project_id: ProjectId,
    /// Who wrote it.
    pub contact_id: ContactId,
    /// The record the conversation is about.
    pub record: RecordRef,
    /// The mail of ours it answers. Left out when it names none: then nobody knows which series it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<SentMessageId>,
    /// Whether a program wrote it. Such an answer stops nothing.
    pub automatic: bool,
}

impl Event for AnswerReceived {
    const TYPE: EventType = EventType::from_static("inbox.message.received.v1");
    const DESCRIPTION: &'static str = "A person or a program of theirs answered.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.conversation_id.uuid())
    }
}

/// An answer was sorted, or a person corrected it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnswerClassified {
    /// The conversation.
    pub conversation_id: ConversationId,
    /// The message.
    pub message_id: ThreadMessageId,
    /// Its project.
    pub project_id: ProjectId,
    /// Who wrote it.
    pub contact_id: ContactId,
    /// The record the conversation is about.
    pub record: RecordRef,
    /// The mail of ours it answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<SentMessageId>,
    /// Whether a program wrote it. A person can say so of an answer that only sounded like it.
    pub automatic: bool,
    /// The class.
    pub class: AnswerClass,
    /// Whether that is sure. It always is after a person decided.
    pub sure: bool,
}

impl Event for AnswerClassified {
    const TYPE: EventType = EventType::from_static("inbox.message.classified.v1");
    const DESCRIPTION: &'static str = "It is known what a person who answered wants.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.conversation_id.uuid())
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::{ModuleId, RecordKind};
    use ever_pinler_events_api::{EventDecl, personal_data};
    use serde_json::{Value, json};

    use super::*;
    use crate::sent::sent;

    const ID: Uuid = Uuid::nil();

    fn letter() -> RecordRef {
        let (module, kind) = (
            ModuleId::from_static("mentions"),
            RecordKind::from_static("pitch"),
        );
        RecordRef::new(module, kind, ID)
    }

    #[test]
    fn no_event_holds_anything_about_a_person_but_ids() {
        for declared in [
            EventDecl::of::<AnswerReceived>(),
            EventDecl::of::<AnswerClassified>(),
        ] {
            assert_eq!(personal_data(&declared), [] as [String; 0]);
        }
    }

    #[test]
    fn the_events_say_what_was_answered_and_how_it_was_sorted() {
        let received = AnswerReceived {
            conversation_id: ConversationId(ID),
            message_id: ThreadMessageId(ID),
            project_id: ProjectId(ID),
            contact_id: ContactId(ID),
            record: letter(),
            answers: Some(sent(7)),
            automatic: false,
        };
        let mut expected = json!({
            "conversationId": ID, "messageId": ID, "projectId": ID, "contactId": ID,
            "record": { "module": "mentions", "kind": "pitch", "id": ID },
            "answers": Uuid::from_u128(7), "automatic": false,
        });
        assert_eq!(serde_json::to_value(&received).expect("JSON"), expected);
        assert_eq!(received.record(), Some(ID));

        let classified = AnswerClassified {
            conversation_id: ConversationId(ID),
            message_id: ThreadMessageId(ID),
            project_id: ProjectId(ID),
            contact_id: ContactId(ID),
            record: letter(),
            answers: Some(sent(7)),
            automatic: false,
            class: AnswerClass::NotNow,
            sure: true,
        };
        expected["class"] = Value::from("not-now");
        expected["sure"] = Value::from(true);
        assert_eq!(serde_json::to_value(&classified).expect("JSON"), expected);
        assert_eq!(classified.record(), Some(ID));
    }
}
