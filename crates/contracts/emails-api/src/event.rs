// SPDX-License-Identifier: Apache-2.0
//! What others hear of an e-mail: that it was approved, began, paused, ended. No name, no subject and nobody who gets it.

use ever_pinler_core::name::EventType;
use ever_pinler_core::record::RecordRef;
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::email::{EmailId, Halt};

/// The e-mail an event is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AboutEmail {
    /// The e-mail.
    pub send_id: EmailId,
    /// Its project.
    pub project_id: ProjectId,
    /// The record of another part it belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<RecordRef>,
    /// Which sending of it, from 1. A second one goes to people who got nothing in the first.
    pub round: u8,
}

/// A person said yes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EmailApproved {
    /// The e-mail.
    #[serde(flatten)]
    pub about: AboutEmail,
    /// To how many people it goes.
    pub people: u32,
}

/// The first mail left.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EmailStarted {
    /// The e-mail.
    #[serde(flatten)]
    pub about: AboutEmail,
    /// To how many people it goes. For one people come into one by one, how many came so far.
    pub people: u32,
}

/// It stands still.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EmailPaused {
    /// The e-mail.
    #[serde(flatten)]
    pub about: AboutEmail,
    /// Why.
    pub code: Halt,
    /// How many people wait for their mail.
    pub waiting: u32,
}

/// How an e-mail ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Ended {
    /// Nobody was left who can get it.
    Done,
    /// Something ended it before that.
    Stopped(Halt),
}

/// It is over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EmailFinished {
    /// The e-mail.
    #[serde(flatten)]
    pub about: AboutEmail,
    /// How.
    pub how: Ended,
    /// How many mails the mail service took.
    pub sent: u32,
    /// How many of its people got none all the same.
    pub not_sent: u32,
}

macro_rules! events {
    ($($event:ident, $name:literal, $about:literal;)*) => {
        $(impl Event for $event {
            const TYPE: EventType = EventType::from_static($name);
            const DESCRIPTION: &'static str = $about;
            const AUDIENCES: &'static [Audience] = &[Audience::Parts];

            fn record(&self) -> Option<Uuid> {
                Some(self.about.send_id.uuid())
            }
        })*

        #[cfg(test)]
        fn declared() -> Vec<ever_pinler_events_api::EventDecl> {
            vec![$(ever_pinler_events_api::EventDecl::of::<$event>()),*]
        }
    };
}

events! {
    EmailApproved, "emails.email.approved.v1", "A person said yes to an e-mail to a group of people.";
    EmailStarted, "emails.email.started.v1", "The first mail of an e-mail to a group left.";
    EmailPaused, "emails.email.paused.v1", "An e-mail to a group stands still.";
    EmailFinished, "emails.email.finished.v1", "An e-mail to a group is over.";
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::{ModuleId, RecordKind};
    use ever_pinler_events_api::personal_data;
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn no_event_holds_anything_about_a_person() {
        for event in declared() {
            let found = personal_data(&event);
            assert_eq!(found, [] as [String; 0], "{:?}", event.event_type);
        }
    }

    fn about(record: Option<RecordRef>) -> AboutEmail {
        AboutEmail {
            send_id: EmailId(Uuid::from_u128(1)),
            project_id: ProjectId(Uuid::from_u128(2)),
            record,
            round: 1,
        }
    }

    #[test]
    fn an_event_is_written_like_this() {
        let step = RecordRef::new(
            ModuleId::from_static("automation"),
            RecordKind::from_static("step"),
            Uuid::from_u128(3),
        );
        let paused = EmailPaused {
            about: about(Some(step)),
            code: Halt::TooManyFailed,
            waiting: 2814,
        };
        let expected = json!({
            "sendId": Uuid::from_u128(1),
            "projectId": Uuid::from_u128(2),
            "record": { "module": "automation", "kind": "step", "id": Uuid::from_u128(3) },
            "round": 1,
            "code": "too-many-failed",
            "waiting": 2814,
        });
        assert_eq!(serde_json::to_value(&paused).expect("JSON"), expected);
        assert_eq!(paused.record(), Some(Uuid::from_u128(1)));
    }

    #[test]
    fn an_end_says_how() {
        let ended = |how| {
            let finished = EmailFinished {
                about: about(None),
                how,
                sent: 4012,
                not_sent: 6,
            };
            let written = serde_json::to_value(finished).expect("JSON");
            assert!(written.get("record").is_none());
            written["how"].clone()
        };
        assert_eq!(ended(Ended::Done), Value::from("done"));
        let stopped = ended(Ended::Stopped(Halt::PartOff));
        assert_eq!(stopped, json!({ "stopped": "part-off" }));
    }
}
