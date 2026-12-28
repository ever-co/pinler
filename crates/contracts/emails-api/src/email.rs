// SPDX-License-Identifier: Apache-2.0
//! An e-mail, as others see it.

use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::figure::EmailFigures;

ever_pinler_core::id_type!(
    /// An e-mail: one text for many people. The mail one person gets is a message of `delivery`.
    EmailId
);

impl EmailId {
    /// The e-mail as a record, the way a message and a row in Your turn name it.
    #[must_use]
    pub const fn record(self) -> RecordRef {
        let module = ModuleId::from_static("emails");
        let kind = RecordKind::from_static("email");
        RecordRef::new(module, kind, self.0)
    }
}

/// Where an e-mail is.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum EmailState {
    /// Somebody writes it.
    Draft,
    /// It waits for the yes of a person.
    Waits,
    /// A person said yes, and nothing left yet.
    Approved,
    /// It goes out. An e-mail people come into one by one stays here until somebody stops it.
    Sending,
    /// It stands still, and [`Email::why`] says why.
    Paused,
    /// Nobody is left who can get it.
    Done,
    /// It ended before that. Nothing starts it again.
    Stopped,
}

impl EmailState {
    /// Every one of them, in the order they come.
    pub const ALL: [Self; 7] = [
        Self::Draft,
        Self::Waits,
        Self::Approved,
        Self::Sending,
        Self::Paused,
        Self::Done,
        Self::Stopped,
    ];

    /// Whether nothing of it goes out any more.
    #[must_use]
    pub const fn is_over(self) -> bool {
        matches!(self, Self::Done | Self::Stopped)
    }
}

/// Why an e-mail stands still, ended, or lost its yes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Halt {
    /// Somebody of the team did it.
    APerson,
    /// Too many of the first ones did not go out or came back.
    TooManyFailed,
    /// The sender has another name, address or company than the one somebody said yes to.
    SenderChanged,
    /// Its audience was put away.
    AudiencePutAway,
    /// Its time came without a yes.
    TimeOver,
    /// It waited longer than it may for a part that is off.
    PartOff,
}

impl Halt {
    /// Every one of them.
    pub const ALL: [Self; 6] = [
        Self::APerson,
        Self::TooManyFailed,
        Self::SenderChanged,
        Self::AudiencePutAway,
        Self::TimeOver,
        Self::PartOff,
    ];

    /// What a person reads, where nothing says it better, such as the name of who paused it.
    #[must_use]
    pub const fn sentence(self) -> &'static str {
        match self {
            Self::APerson => "Somebody of the team did this.",
            Self::TooManyFailed => {
                "Too many of the first ones did not arrive. Look at them before the rest goes out."
            }
            Self::SenderChanged => "The sender changed. Read it again.",
            Self::AudiencePutAway => "The audience was put away, so nobody else gets this.",
            Self::TimeOver => "The time is over. Choose a new one.",
            Self::PartOff => "A part it needs was off for too long.",
        }
    }
}

/// What others know of an e-mail. Its text stays with `templates`, and its people stay where they are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Email {
    /// Its id.
    pub id: EmailId,
    /// Its project.
    pub project: ProjectId,
    /// Its name in the list. The people who get it never see it.
    pub name: String,
    /// The record of another part it belongs to, such as a step of a series.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<RecordRef>,
    /// Where it is.
    pub state: EmailState,
    /// Why it is there, when it paused, stopped or lost its yes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Halt>,
    /// How many people it goes to: the number of the yes, or how many came into it one by one. Whoever is left out is not
    /// among them. Nothing here while nobody was counted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub people: Option<u32>,
    /// How many of them wait for their mail.
    pub waiting: u32,
    /// How many get none, each with a [reason](crate::LeftOut) of their own.
    pub left_out: u32,
    /// When the first mail left.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub first_at: Option<OffsetDateTime>,
    /// When the last one left so far.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub last_at: Option<OffsetDateTime>,
    /// What came of it.
    pub figures: EmailFigures,
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn an_e_mail_is_a_record_of_its_module() {
        let id = EmailId(Uuid::from_u128(7));
        assert_eq!(id.record().to_string(), format!("emails:email:{id}"));
    }

    #[test]
    fn only_two_states_are_the_end() {
        let over: Vec<EmailState> = EmailState::ALL
            .into_iter()
            .filter(|state| state.is_over())
            .collect();
        assert_eq!(over, [EmailState::Done, EmailState::Stopped]);
    }

    #[test]
    fn every_halt_has_a_short_sentence_of_its_own() {
        let sentences = Halt::ALL.map(Halt::sentence);
        for (index, sentence) in sentences.iter().enumerate() {
            assert!(sentence.ends_with('.'), "{sentence}");
            assert!(sentence.split(' ').count() <= 20, "{sentence}");
            assert!(!sentences[..index].contains(sentence), "{sentence}");
        }
    }

    #[test]
    fn states_are_written_as_the_page_and_the_api_name_them() {
        let written = serde_json::to_value(EmailState::ALL).expect("JSON");
        let expected = json!([
            "draft", "waits", "approved", "sending", "paused", "done", "stopped"
        ]);
        assert_eq!(written, expected);
        let written = serde_json::to_value(Halt::APerson).expect("JSON");
        assert_eq!(written, "a-person");
    }
}
