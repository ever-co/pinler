// SPDX-License-Identifier: Apache-2.0
//! What the module `delivery` tells the others. Never an address, a name, a subject or a text.

use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::EventType;
use ever_pinler_core::record::RecordRef;
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_inbox_api::{GroupId, SenderId, SentMessageId};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_templates_api::VersionId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::entry::EntryId;
use crate::reason::{EntryReason, Level};
use crate::sender::PauseReason;
use crate::standing::NotSent;

/// The message an event is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AboutMessage {
    /// The message.
    pub message_id: SentMessageId,
    /// The project that wrote it.
    pub project_id: ProjectId,
    /// Who got it. Left out for a test to oneself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_id: Option<ContactId>,
    /// What it was for.
    pub purpose: PurposeKind,
    /// The record it belongs to.
    pub record: RecordRef,
    /// The messages it went out with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<GroupId>,
    /// The version of its text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_id: Option<VersionId>,
}

/// The mail service took a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageSent {
    /// The message.
    #[serde(flatten)]
    pub about: AboutMessage,
}

/// A message arrived.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageDelivered {
    /// The message.
    #[serde(flatten)]
    pub about: AboutMessage,
}

/// A message came back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageBounced {
    /// The message.
    #[serde(flatten)]
    pub about: AboutMessage,
    /// Whether the address takes no mail at all. Else the mail did not arrive this time.
    pub for_good: bool,
}

/// Somebody marked a message as spam.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageComplained {
    /// The message.
    #[serde(flatten)]
    pub about: AboutMessage,
}

/// Somebody pressed a link of a message. A program that opens every link counts as nobody.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageClicked {
    /// The message.
    #[serde(flatten)]
    pub about: AboutMessage,
    /// The number of the link in its text, from 1.
    pub link: u16,
}

/// A message did not go out and will not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MessageFailed {
    /// The message.
    #[serde(flatten)]
    pub about: AboutMessage,
    /// Why.
    pub code: NotSent,
}

/// Somebody came on the list "do not write".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddressSuppressed {
    /// The entry.
    pub entry_id: EntryId,
    /// The project that noted it.
    pub project_id: ProjectId,
    /// Who it is about, when this project knows them. Left out for an address nobody here knows and for a company.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_id: Option<ContactId>,
    /// How far it goes.
    pub level: Level,
    /// Why.
    pub reason: EntryReason,
}

/// An entry of the list was taken back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddressLifted {
    /// The entry.
    pub entry_id: EntryId,
    /// The project that noted it.
    pub project_id: ProjectId,
    /// Who it was about, when this project knows them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_id: Option<ContactId>,
    /// How far it went.
    pub level: Level,
    /// Why it was there.
    pub reason: EntryReason,
}

/// What failed most in a group that is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum HeldBecause {
    /// The mail service refused them.
    Refused,
    /// They came back.
    Bounced,
}

/// The rest of a group waits for a person, because too many of the first ones failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GroupHeld {
    /// The group.
    pub group_id: GroupId,
    /// Its project.
    pub project_id: ProjectId,
    /// The record it belongs to.
    pub record: RecordRef,
    /// What failed most.
    pub code: HeldBecause,
}

/// A sender was paused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SenderPaused {
    /// The sender.
    pub sender_id: SenderId,
    /// Its project.
    pub project_id: ProjectId,
    /// Why.
    pub code: PauseReason,
}

/// A sender can send: it was set up, or a pause ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SenderReady {
    /// The sender.
    pub sender_id: SenderId,
    /// Its project.
    pub project_id: ProjectId,
}

macro_rules! events {
    ($($event:ident, $name:literal, $about:literal, |$one:ident| $record:expr;)*) => {
        $(impl Event for $event {
            const TYPE: EventType = EventType::from_static($name);
            const DESCRIPTION: &'static str = $about;
            const AUDIENCES: &'static [Audience] = &[Audience::Parts];

            fn record(&self) -> Option<Uuid> {
                let $one = self;
                Some($record)
            }
        })*

        #[cfg(test)]
        fn declared() -> Vec<ever_pinler_events_api::EventDecl> {
            vec![$(ever_pinler_events_api::EventDecl::of::<$event>()),*]
        }
    };
}

events! {
    MessageSent, "delivery.message.sent.v1", "The mail service took a message.", |one| one.about.message_id.uuid();
    MessageDelivered, "delivery.message.delivered.v1", "A message arrived.", |one| one.about.message_id.uuid();
    MessageBounced, "delivery.message.bounced.v1", "A message came back.", |one| one.about.message_id.uuid();
    MessageComplained, "delivery.message.complained.v1", "Somebody marked a message as spam.", |one| one.about.message_id.uuid();
    MessageClicked, "delivery.message.clicked.v1", "Somebody pressed a link of a message.", |one| one.about.message_id.uuid();
    MessageFailed, "delivery.message.failed.v1", "A message did not go out and will not.", |one| one.about.message_id.uuid();
    AddressSuppressed, "delivery.address.suppressed.v1", "Somebody came on the list of whom nobody writes to.", |one| one.entry_id.uuid();
    AddressLifted, "delivery.address.lifted.v1", "Somebody may be written to again.", |one| one.entry_id.uuid();
    GroupHeld, "delivery.group.held.v1", "The rest of a sending waits, because too many of the first ones failed.", |one| one.group_id.uuid();
    SenderPaused, "delivery.sender.paused.v1", "A sender was paused.", |one| one.sender_id.uuid();
    SenderReady, "delivery.sender.ready.v1", "A sender can send.", |one| one.sender_id.uuid();
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::{ModuleId, RecordKind};
    use ever_pinler_events_api::personal_data;
    use serde_json::json;

    use super::*;
    use crate::reason::BlockReason;

    const ID: Uuid = Uuid::nil();

    #[test]
    fn eleven_events_hold_nothing_about_a_person_but_ids() {
        let declared = declared();
        assert_eq!(declared.len(), 11);
        for event in declared {
            assert_eq!(
                personal_data(&event),
                [] as [String; 0],
                "{}",
                event.event_type.as_str()
            );
        }
    }

    #[test]
    fn a_message_that_failed_says_which_one_and_why() {
        let (module, kind) = (
            ModuleId::from_static("emails"),
            RecordKind::from_static("email"),
        );
        let failed = MessageFailed {
            about: AboutMessage {
                message_id: SentMessageId(ID),
                project_id: ProjectId(ID),
                contact_id: Some(ContactId(ID)),
                purpose: PurposeKind::Marketing,
                record: RecordRef::new(module, kind, ID),
                group_id: Some(GroupId(ID)),
                version_id: None,
            },
            code: NotSent::Blocked(BlockReason::Complaint),
        };
        assert_eq!(failed.record(), Some(ID));
        let written = serde_json::to_value(&failed).expect("JSON");
        let expected = json!({
            "messageId": ID,
            "projectId": ID,
            "contactId": ID,
            "purpose": "marketing",
            "record": { "module": "emails", "kind": "email", "id": ID },
            "groupId": ID,
            "code": { "blocked": "complaint" },
        });
        assert_eq!(written, expected);
        let back: MessageFailed = serde_json::from_value(written).expect("the same event");
        assert_eq!(back, failed);
    }
}
