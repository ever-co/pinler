// SPDX-License-Identifier: Apache-2.0
//! The proof that somebody wrote and may get an answer.

use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::class::Sorted;
use crate::conversation::{Conversation, ConversationId};
use crate::message::ThreadMessageId;
use crate::refusals::{conversation_not_found, never_again, nothing_to_answer};

/// Why nobody may write back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum NoReply {
    /// There is no such conversation in this project, or it is gone.
    NoConversation,
    /// The person wrote nothing themselves. An automatic answer is no answer.
    NothingToAnswer,
    /// Their last word is that they want no mail any more.
    NeverAgain,
}

impl NoReply {
    /// The refusal a person reads.
    #[must_use]
    pub fn problem(self) -> Problem {
        match self {
            Self::NoConversation => conversation_not_found(),
            Self::NothingToAnswer => nothing_to_answer(),
            Self::NeverAgain => never_again(),
        }
    }
}

/// That a person said in a project, in any conversation, that they want no mail any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NeverAgain {
    /// When they said it last.
    pub at: OffsetDateTime,
    /// Whether they wrote again since: a mail from an address of their own, of which the receiving server says that it is
    /// genuine. Nothing else takes a "never again" back. Anybody can write an address into a mail or into a form, and a
    /// note is what somebody here says.
    pub wrote_since: bool,
}

impl NeverAgain {
    /// Whether it still ends the right to answer a word they said at this time.
    #[must_use]
    pub fn holds(self, word_at: OffsetDateTime) -> bool {
        !self.wrote_since || self.at >= word_at
    }
}

/// That a person wrote in a conversation, and that their last word was not "never again" when this was made.
///
/// Only the module `inbox` issues one. Nobody else can write one down:
///
/// ```compile_fail,E0451
/// # use ever_pinler_inbox_api::{ConversationId, ReplyProof, ThreadMessageId};
/// # use ever_pinler_core::id::ContactId;
/// # use ever_pinler_projects_api::ProjectId;
/// # fn made(
/// #     project: ProjectId, conversation: ConversationId, contact: ContactId, message: ThreadMessageId,
/// # ) -> ReplyProof {
/// ReplyProof { project, conversation, contact, message }
/// # }
/// ```
///
/// It can be read back from JSON, so it guards against mistakes and is no lock. `delivery` asks whether it still holds
/// right before the send.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ReplyProof {
    project: ProjectId,
    conversation: ConversationId,
    contact: ContactId,
    message: ThreadMessageId,
}

impl ReplyProof {
    /// The proof for a conversation as it is now, or the reason why there is none.
    ///
    /// `never_again` is what this person last said about it in this project, in any conversation and under any id they have.
    /// It ends the right in each one, until they write again themselves, and then in each whose last word is not newer.
    pub fn issue(
        conversation: &Conversation,
        never_again: Option<NeverAgain>,
    ) -> Result<Self, NoReply> {
        let word = conversation.last_word.as_ref();
        let word = word.ok_or(NoReply::NothingToAnswer)?;
        let sorted = word.sorted.as_ref();
        let says_so = sorted.is_some_and(Sorted::ends_the_right_to_reply);
        if says_so || never_again.is_some_and(|never| never.holds(word.at)) {
            return Err(NoReply::NeverAgain);
        }
        Ok(Self {
            project: conversation.project,
            conversation: conversation.id,
            contact: conversation.contact,
            message: word.message,
        })
    }

    /// The project.
    #[must_use]
    pub const fn project(&self) -> ProjectId {
        self.project
    }

    /// The conversation.
    #[must_use]
    pub const fn conversation(&self) -> ConversationId {
        self.conversation
    }

    /// The person.
    #[must_use]
    pub const fn contact(&self) -> ContactId {
        self.contact
    }

    /// The message that is answered: the last one they wrote themselves.
    #[must_use]
    pub const fn message(&self) -> ThreadMessageId {
        self.message
    }
}
