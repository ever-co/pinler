// SPDX-License-Identifier: Apache-2.0
//! What the module `people` tells the others. Never a name, an address, a tag in words or a value of a field.

use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::EventType;
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::audience::SegmentId;
use crate::source::SourceKind;

ever_pinler_core::id_type!(
    /// A tag of a project. Its name can change, its id stays.
    TagId
);

/// A project got to know somebody.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContactCreated {
    /// The person.
    pub contact_id: ContactId,
    /// The project.
    pub project_id: ProjectId,
    /// How they got in.
    pub source: SourceKind,
}

/// A group of details of a person.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum ContactPart {
    /// Their first or last name.
    Name,
    /// Their address.
    Address,
    /// Where they work.
    Company,
    /// Their phone number.
    Phone,
    /// Their country, language or time zone.
    Place,
    /// What somebody wrote down about them.
    Note,
    /// A field the project has of its own.
    Custom,
    /// Their tags.
    Tags,
    /// Where they come from.
    Source,
    /// What a part learned about them.
    Facts,
    /// What came of it: won, lost or open.
    Outcome,
}

/// Something about somebody changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContactUpdated {
    /// The person.
    pub contact_id: ContactId,
    /// The project.
    pub project_id: ProjectId,
    /// What changed, each once. Whoever needs the value asks for it.
    pub parts: Vec<ContactPart>,
}

/// Somebody got a tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TagAdded {
    /// The person.
    pub contact_id: ContactId,
    /// The project.
    pub project_id: ProjectId,
    /// The tag.
    pub tag_id: TagId,
}

/// Two people of a project were one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContactMerged {
    /// The person who stayed.
    pub contact_id: ContactId,
    /// The project.
    pub project_id: ProjectId,
    /// The id that is one of theirs now.
    pub merged_id: ContactId,
}

/// A merge was taken back, so an id belongs to a person of its own again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContactParted {
    /// The person it had been merged into.
    pub contact_id: ContactId,
    /// The project.
    pub project_id: ProjectId,
    /// The id that is its own again.
    pub parted_id: ContactId,
}

/// Somebody was erased. Modules lose what they know through their data plan, so this is for whoever stands outside.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContactErased {
    /// The id nobody has any more.
    pub contact_id: ContactId,
    /// The project, when it was only this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<ProjectId>,
}

/// Somebody belongs to a segment now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SegmentEntered {
    /// The segment.
    pub segment_id: SegmentId,
    /// The project.
    pub project_id: ProjectId,
    /// The person.
    pub contact_id: ContactId,
}

/// Somebody no longer belongs to a segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SegmentLeft {
    /// The segment.
    pub segment_id: SegmentId,
    /// The project.
    pub project_id: ProjectId,
    /// The person.
    pub contact_id: ContactId,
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
    ContactCreated, "people.contact.created.v1", "A project got to know somebody.", |one| one.contact_id.uuid();
    ContactUpdated, "people.contact.updated.v1", "Something about somebody changed.", |one| one.contact_id.uuid();
    TagAdded, "people.tag.added.v1", "Somebody got a tag.", |one| one.contact_id.uuid();
    ContactMerged, "people.contact.merged.v1", "Two people of a project were one.", |one| one.contact_id.uuid();
    ContactParted, "people.contact.parted.v1", "A merge was taken back.", |one| one.contact_id.uuid();
    ContactErased, "people.contact.erased.v1", "Somebody was erased.", |one| one.contact_id.uuid();
    SegmentEntered, "people.segment.entered.v1", "Somebody belongs to a segment now.", |one| one.segment_id.uuid();
    SegmentLeft, "people.segment.left.v1", "Somebody no longer belongs to a segment.", |one| one.segment_id.uuid();
}

#[cfg(test)]
mod tests {
    use ever_pinler_events_api::{EventDecl, personal_data};
    use serde_json::json;

    use super::*;

    const ADA: ContactId = ContactId(Uuid::from_u128(1));
    const BOATS: ProjectId = ProjectId(Uuid::from_u128(2));

    #[test]
    fn the_events_hold_nothing_about_a_person_but_ids() {
        let declared = declared();
        assert_eq!(declared.len(), 8);
        for event in declared {
            let name = event.event_type.as_str().to_owned();
            assert_eq!(personal_data(&event), [] as [String; 0], "{name}");
        }
    }

    /// What must never be declared: the check of the events finds it.
    #[derive(Debug, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "camelCase")]
    struct ContactRenamed {
        contact_id: ContactId,
        name: String,
    }

    impl Event for ContactRenamed {
        const TYPE: EventType = EventType::from_static("people.contact.renamed.v1");
        const DESCRIPTION: &'static str = "Somebody has another name.";
        const AUDIENCES: &'static [Audience] = &[Audience::Parts];

        fn record(&self) -> Option<Uuid> {
            Some(self.contact_id.uuid())
        }
    }

    #[test]
    fn an_event_with_a_name_in_it_is_refused() {
        let found = personal_data(&EventDecl::of::<ContactRenamed>());
        let is_found = found.iter().any(|one| one.contains("name"));
        assert!(is_found, "{found:?}");
    }

    #[test]
    fn an_event_reads_back_as_it_was_written() {
        let updated = ContactUpdated {
            contact_id: ADA,
            project_id: BOATS,
            parts: vec![ContactPart::Place, ContactPart::Outcome],
        };
        let written = serde_json::to_value(&updated).expect("JSON");
        let expected = json!({
            "contactId": ADA,
            "projectId": BOATS,
            "parts": ["place", "outcome"],
        });
        assert_eq!(written, expected);
        let back: ContactUpdated = serde_json::from_value(written).expect("the same event");
        assert_eq!(back, updated);
        assert_eq!(back.record(), Some(ADA.uuid()));
        let everywhere = ContactErased {
            contact_id: ADA,
            project_id: None,
        };
        let written = serde_json::to_value(&everywhere).expect("JSON");
        assert_eq!(written, json!({ "contactId": ADA }));
    }
}
