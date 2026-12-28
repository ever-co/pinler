// SPDX-License-Identifier: Apache-2.0
//! What the module `subscribers` tells the others, and how the same events read outside. Never an address or a name.

use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::{EventType, OutsideName, RecordKind};
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_receivers_api::OutsideEventDecl;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::consent::WithdrawnHow;
use crate::membership::{AudienceId, ConfirmationId, MembershipId, MembershipState};

/// What came of a sign-up. One with a text that is no address tells nobody.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum SignupOutcome {
    /// They joined and have to confirm.
    CreatedPending,
    /// They joined.
    CreatedSubscribed,
    /// They were in already.
    AlreadySubscribed,
    /// They had not confirmed yet.
    AlreadyPending,
    /// They had left, and have to confirm that they are back.
    PreviouslyUnsubscribed,
    /// Nobody writes to them.
    Suppressed,
}

/// Why nobody writes to somebody any more. The words are the ones of the list "do not write". Whoever left one audience or
/// was erased has an event of their own.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum SuppressedBecause {
    /// They want no mail at all.
    UnsubscribeAll,
    /// They marked a mail as spam.
    Complaint,
    /// Their address does not exist.
    HardBounce,
    /// The law forbids it.
    Legal,
    /// Somebody of the workspace put them on the list.
    Manual,
    /// They want nothing more from this product.
    NotThisProduct,
}

impl SuppressedBecause {
    /// Every one of them.
    pub const ALL: [Self; 6] = [
        Self::UnsubscribeAll,
        Self::Complaint,
        Self::HardBounce,
        Self::Legal,
        Self::Manual,
        Self::NotThisProduct,
    ];
}

/// Somebody signed up, for the first time or again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SignupReceived {
    /// The person.
    pub contact_id: ContactId,
    /// The project.
    pub project_id: ProjectId,
    /// The audience.
    pub audience_id: AudienceId,
    /// Their membership. Somebody nobody writes to may have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub membership_id: Option<MembershipId>,
    /// What came of it.
    pub outcome: SignupOutcome,
}

/// Somebody confirmed that they want the mail of an audience.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MembershipConfirmed {
    /// Their membership.
    pub membership_id: MembershipId,
    /// The person.
    pub contact_id: ContactId,
    /// The project.
    pub project_id: ProjectId,
    /// The audience.
    pub audience_id: AudienceId,
    /// Which time it was. An event from before confirmations had an id says none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmation_id: Option<ConfirmationId>,
}

/// Somebody left an audience.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MembershipUnsubscribed {
    /// Their membership.
    pub membership_id: MembershipId,
    /// The person.
    pub contact_id: ContactId,
    /// The project.
    pub project_id: ProjectId,
    /// The audience.
    pub audience_id: AudienceId,
    /// How they said so.
    pub how: WithdrawnHow,
}

/// The details of somebody in an audience changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProfileUpdated {
    /// The person.
    pub contact_id: ContactId,
    /// The project.
    pub project_id: ProjectId,
}

/// Nobody writes to a subscriber any more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonSuppressed {
    /// The person.
    pub contact_id: ContactId,
    /// The project whose subscriber they are.
    pub project_id: ProjectId,
    /// Why.
    pub reason: SuppressedBecause,
}

/// A subscriber was erased.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonErased {
    /// The id nobody has any more.
    pub contact_id: ContactId,
    /// The project whose subscriber they were.
    pub project_id: ProjectId,
}

/// Somebody came with an import. An import sends no other event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonImported {
    /// The person.
    pub contact_id: ContactId,
    /// The project.
    pub project_id: ProjectId,
    /// The audience.
    pub audience_id: AudienceId,
    /// Where they stand in it.
    pub status: MembershipState,
}

macro_rules! events {
    ($($event:ident, $name:literal, $about:literal;)*) => {
        $(impl Event for $event {
            const TYPE: EventType = EventType::from_static($name);
            const DESCRIPTION: &'static str = $about;
            const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::Webhooks];

            fn record(&self) -> Option<Uuid> {
                Some(self.contact_id.uuid())
            }
        })*

        #[cfg(test)]
        fn declared() -> Vec<ever_pinler_events_api::EventDecl> {
            vec![$(ever_pinler_events_api::EventDecl::of::<$event>()),*]
        }
    };
}

events! {
    SignupReceived, "subscribers.signup.received.v1", "Somebody signed up, for the first time or again.";
    MembershipConfirmed, "subscribers.membership.confirmed.v1", "Somebody confirmed that they want the mail.";
    MembershipUnsubscribed, "subscribers.membership.unsubscribed.v1", "Somebody left an audience.";
    ProfileUpdated, "subscribers.profile.updated.v1", "The details of a subscriber changed.";
    PersonSuppressed, "subscribers.person.suppressed.v1", "Nobody writes to a subscriber any more.";
    PersonErased, "subscribers.person.erased.v1", "A subscriber was erased.";
    PersonImported, "subscribers.person.imported.v1", "Somebody came with an import.";
}

/// Where a subscriber can be read. Every event of this module is about one.
const SUBSCRIBER: &str = "/v1/subscribers/{record}";

/// How the events of this module read outside. Their names there are older than the rule for names inside, and a site that
/// listens to them must not notice.
#[must_use]
pub fn outside_events() -> Vec<OutsideEventDecl> {
    let contact_id = ContactId(made_up(0x01));
    let project_id = ProjectId(made_up(0x02));
    let audience_id = AudienceId(made_up(0x03));
    let membership_id = MembershipId(made_up(0x24));
    vec![
        known_as(
            OutsideName::from_static("subscriber.signup.v1"),
            &SignupReceived {
                contact_id,
                project_id,
                audience_id,
                membership_id: Some(membership_id),
                outcome: SignupOutcome::CreatedPending,
            },
            "Somebody signed up for an audience.",
        )
        .read_at(SUBSCRIBER),
        known_as(
            OutsideName::from_static("subscriber.confirmed.v1"),
            &MembershipConfirmed {
                membership_id,
                contact_id,
                project_id,
                audience_id,
                confirmation_id: None,
            },
            "Somebody confirmed that they want the mail of an audience.",
        )
        .read_at(SUBSCRIBER),
        known_as(
            OutsideName::from_static("subscriber.unsubscribed.v1"),
            &MembershipUnsubscribed {
                membership_id,
                contact_id,
                project_id,
                audience_id,
                how: WithdrawnHow::Link,
            },
            "Somebody left an audience.",
        )
        .read_at(SUBSCRIBER),
        known_as(
            OutsideName::from_static("subscriber.updated.v1"),
            &ProfileUpdated {
                contact_id,
                project_id,
            },
            "Somebody changed their details.",
        )
        .read_at(SUBSCRIBER),
        known_as(
            OutsideName::from_static("subscriber.suppressed.v1"),
            &PersonSuppressed {
                contact_id,
                project_id,
                reason: SuppressedBecause::Complaint,
            },
            "A subscriber may not be written to any more.",
        )
        .read_at(SUBSCRIBER),
        known_as(
            OutsideName::from_static("subscriber.erased.v1"),
            &PersonErased {
                contact_id,
                project_id,
            },
            "A subscriber was erased. Delete what you keep about them.",
        ),
        known_as(
            OutsideName::from_static("subscriber.imported.v1"),
            &PersonImported {
                contact_id,
                project_id,
                audience_id,
                status: MembershipState::Subscribed,
            },
            "Somebody came into an audience with an import.",
        )
        .read_at(SUBSCRIBER),
    ]
}

fn known_as<E: Event>(outside: OutsideName, example: &E, says: &str) -> OutsideEventDecl {
    OutsideEventDecl::of(example, RecordKind::from_static("contact"), says).called(outside)
}

/// The id of a made-up record.
const fn made_up(number: u128) -> Uuid {
    Uuid::from_u128(0x0193_a000_0000_7000_8000_0000_0000_0000 + number)
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::declaration::Declaration as _;
    use ever_pinler_events_api::personal_data;
    use ever_pinler_receivers_api::outside_problems;
    use ever_pinler_receivers_api::testing::differences_from_table;
    use serde_json::json;

    use super::*;

    const ADA: ContactId = ContactId(Uuid::from_u128(1));
    const BOATS: ProjectId = ProjectId(Uuid::from_u128(2));

    #[test]
    fn no_event_holds_anything_about_a_person_but_ids() {
        for event in declared() {
            let name = event.event_type.as_str().to_owned();
            assert_eq!(personal_data(&event), [] as [String; 0], "{name}");
        }
    }

    #[test]
    fn every_event_has_the_name_outside_that_sites_know() {
        let known = [
            "subscriber.signup.v1",
            "subscriber.confirmed.v1",
            "subscriber.unsubscribed.v1",
            "subscriber.updated.v1",
            "subscriber.suppressed.v1",
            "subscriber.erased.v1",
            "subscriber.imported.v1",
        ];
        let said = outside_events();
        let named: Vec<&str> = said.iter().map(|one| one.outside.as_str()).collect();
        assert_eq!(named, known);
        let events = declared();
        let inside = events.iter().map(|event| &event.event_type);
        assert!(inside.eq(said.iter().map(|one| &one.event)));
    }

    #[test]
    fn every_event_reads_outside_as_the_table_says() {
        let said = outside_events();
        assert_eq!(outside_problems(&declared(), &said), [] as [String; 0]);
        assert_eq!(differences_from_table(&said), [] as [String; 0]);
        for one in said {
            assert_eq!(one.problems(), [] as [String; 0], "{}", one.outside);
        }
    }

    #[test]
    fn a_confirmation_from_before_they_had_an_id_is_still_read() {
        let old = json!({
            "membershipId": Uuid::from_u128(4),
            "contactId": ADA,
            "projectId": BOATS,
            "audienceId": Uuid::nil(),
        });
        let mut event: MembershipConfirmed = serde_json::from_value(old.clone()).expect("an event");
        assert_eq!(event.confirmation_id, None);
        assert_eq!(serde_json::to_value(&event).expect("JSON"), old);
        event.confirmation_id = Some(ConfirmationId(Uuid::from_u128(5)));
        let written = serde_json::to_value(&event).expect("JSON");
        assert_eq!(written["confirmationId"], json!(Uuid::from_u128(5)));
    }

    #[test]
    fn a_sign_up_of_somebody_nobody_writes_to_has_no_membership() {
        let received = SignupReceived {
            contact_id: ADA,
            project_id: BOATS,
            audience_id: AudienceId(Uuid::nil()),
            membership_id: None,
            outcome: SignupOutcome::Suppressed,
        };
        let written = serde_json::to_value(&received).expect("JSON");
        let expected = json!({
            "contactId": ADA,
            "projectId": BOATS,
            "audienceId": Uuid::nil(),
            "outcome": "suppressed",
        });
        assert_eq!(written, expected);
        let back: SignupReceived = serde_json::from_value(written).expect("the same event");
        assert_eq!(back, received);
        assert_eq!(back.record(), Some(ADA.uuid()));
    }
}
