// SPDX-License-Identifier: Apache-2.0
//! A conversation, without its texts.

use ever_pinler_core::id::{ContactId, PersonId};
use ever_pinler_core::record::RecordRef;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

use crate::class::Sorted;
use crate::message::ThreadMessageId;

ever_pinler_core::id_type!(
    /// Everything one person and a project wrote to each other about one record.
    ConversationId
);

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// How a conversation began.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ConversationKind {
    /// With a mail of ours.
    Mail,
    /// With a form somebody filled in.
    Form,
}

/// Whose turn it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ConversationState {
    /// An answer waits for somebody here.
    Yours,
    /// We wrote last.
    Theirs,
    /// Somebody here put it off.
    Later,
    /// Nobody waits.
    Done,
}

/// The last thing a person wrote themselves. An automatic answer is none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LastWord {
    /// The message.
    pub message: ThreadMessageId,
    /// When it came.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
    /// How it was sorted. Left out while it was not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sorted: Option<Sorted>,
}

/// A conversation as it is now. Printing it leaves the title out, which can be the subject of a mail.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Conversation {
    /// The conversation.
    pub id: ConversationId,
    /// Its project.
    pub project: ProjectId,
    /// The person.
    pub contact: ContactId,
    /// The record it is about. One record and one person have one conversation.
    pub record: RecordRef,
    /// How it began.
    pub kind: ConversationKind,
    /// What it is about, in words for the team.
    pub title: String,
    /// Whose turn it is.
    pub state: ConversationState,
    /// Who takes care of it, when it was given to somebody.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub given_to: Option<PersonId>,
    /// Since when an answer waits.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub waits_since: Option<OffsetDateTime>,
    /// The last day this person is away, when they said one. It is about a person, so no event holds it.
    #[serde(default, with = "day::option", skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub away_until: Option<Date>,
    /// When the last message came or went.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub last_at: OffsetDateTime,
    /// The last thing the person wrote themselves. Left out while they wrote nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_word: Option<LastWord>,
}

impl std::fmt::Debug for Conversation {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut shown = formatter.debug_struct("Conversation");
        shown.field("id", &self.id).field("project", &self.project);
        shown.field("contact", &self.contact);
        shown.field("record", &self.record);
        shown.field("kind", &self.kind).field("state", &self.state);
        shown.field("last_at", &self.last_at);
        shown.field("last_word", &self.last_word);
        shown.finish_non_exhaustive()
    }
}
