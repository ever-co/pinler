// SPDX-License-Identifier: Apache-2.0
//! One message of a conversation.

use ever_pinler_core::actor::Actor;
use ever_pinler_mailbox_api::AutomaticKind;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::class::Sorted;
use crate::sent::SentMessageId;

ever_pinler_core::id_type!(
    /// One message of a conversation, whoever wrote it.
    ThreadMessageId
);

/// How large the text of a message is at most, in bytes.
pub const TEXT_BYTES: usize = 200 * 1024;

/// The longest title of a conversation, in characters.
pub const TITLE_LENGTH: usize = 300;

/// Who wrote it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    /// We did.
    Ours,
    /// The person did, or a program of theirs.
    Theirs,
}

/// A message with its text. The text is private: it stands in no event, no log and no alert.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ThreadMessage {
    /// The message.
    pub id: ThreadMessageId,
    /// Who wrote it.
    pub direction: Direction,
    /// When it came or went.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
    /// What it says, as plain text. Left out for a mail of ours whose text nobody handed over, and for one of theirs that
    /// came after so many others of the same day that nobody reads them all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The message of `delivery`: this one when it is ours, the one it answers when it is theirs. Left out for an answer
    /// that names none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent: Option<SentMessageId>,
    /// What kind of automatic answer it is. Left out for a person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automatic: Option<AutomaticKind>,
    /// How it was sorted. Left out for ours, for an automatic one and while it was not sorted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sorted: Option<Sorted>,
    /// Who noted it, when it did not come as a mail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noted_by: Option<Actor>,
}

impl std::fmt::Debug for ThreadMessage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut shown = formatter.debug_struct("ThreadMessage");
        shown.field("id", &self.id).field("at", &self.at);
        shown.field("direction", &self.direction);
        shown.field("sorted", &self.sorted);
        shown.finish_non_exhaustive()
    }
}
