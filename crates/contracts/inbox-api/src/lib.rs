// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `inbox`, `inbox.threads@1`.
//!
//! A conversation is everything one person and a project wrote to each other about one record. An answer of a person
//! finds its conversation, gets one of eight classes, and gives the right to write back: a [`ReplyProof`]. While the last
//! word of a person is "never again" there is none.
//!
//! What waits in another part shows in the inbox too, while people answer it where it is: [`InboxElsewhere`] and
//! [`ElsewhereDecl`].
//!
//! No event of this module holds a text, a name or an address. With the feature `testing` there is a fake in memory and
//! the suite that the fake and the module both pass.

mod answers;
mod class;
mod conversation;
mod elsewhere;
mod event;
mod message;
mod proof;
mod refusals;
mod sent;
#[cfg(feature = "testing")]
pub mod testing;
mod threads;

pub use answers::{
    Answers, AnswersAbout, AskAnswers, AskCoverage, Coverage, MAX_ABOUT, MAX_SENDERS, Measured,
    NotMeasured, ReadSpan,
};
pub use class::{AnswerClass, Sorted};
pub use conversation::{
    Conversation, ConversationId, ConversationKind, ConversationState, LastWord,
};
pub use elsewhere::{
    ElsewhereAsked, ElsewhereDecl, ElsewhereLine, ElsewhereTold, InboxElsewhere, MAX_ELSEWHERE,
    NoteElsewhere, OpenElsewhere, ShownElsewhere, WORDS_LENGTH, unknown_kind,
};
pub use event::{AnswerClassified, AnswerReceived};
pub use message::{Direction, TEXT_BYTES, TITLE_LENGTH, ThreadMessage, ThreadMessageId};
pub use proof::{NeverAgain, NoReply, ReplyProof};
pub use refusals::{
    check_message, conversation_not_found, key_in_use, never_again, nothing_to_answer,
    unknown_person,
};
pub use sent::{GroupId, SenderId, SentMail, SentMessageId};
pub use threads::{
    AddMessage, AddedMessage, AskMessages, AskReplyAddresses, AskReplyProof, InboxThreads,
    KEY_LENGTH, MAX_CONVERSATIONS, MAX_OF_A_RECORD, MAX_PAGE, MAX_PROOFS, MAX_SENT, MessagePage,
    OpenConversation, ReadConversations, StartFrom, Started, StillHold, TakeIn, TakenIn,
    WhichConversations,
};
