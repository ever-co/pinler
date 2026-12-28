// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `delivery`.
//!
//! It is the only one that sends mail to people. A [`Purpose`] holds what shows that a message may be sent, and every message
//! goes through the same seven [`STEPS`]. `delivery.send@1` is the one
//! way to send, and `delivery.suppression@1` is its list of whom nobody writes to, with three
//! levels: the workspace, one project, one audience. It is asked before every mail, and one question asks all levels.
//!
//! With the feature `testing` there is a fake in memory and the suite that the fake and the module both pass.

mod entry;
mod event;
mod good_hours;
mod message;
mod order;
mod owner;
mod pace;
mod purpose;
mod reason;
mod refusals;
mod send;
mod sender;
mod standing;
mod suppression;
#[cfg(feature = "testing")]
pub mod testing;
mod wanted;

pub use entry::{
    AddEntry, AddedEntry, EntryFor, EntryId, ImportEntries, ImportOrigin, ImportedEntries,
    ImportedEntry, LiftEntry, LiftedEntry, MAX_KEY, MAX_NOTE, MAX_PEOPLE, ReadFor, SignedUpAgain,
    check_why,
};
pub use event::{
    AboutMessage, AddressLifted, AddressSuppressed, GroupHeld, HeldBecause, MessageBounced,
    MessageClicked, MessageComplained, MessageDelivered, MessageFailed, MessageSent, SenderPaused,
    SenderReady,
};
pub use ever_pinler_inbox_api::{GroupId, SenderId, SentMail, SentMessageId};
pub use good_hours::{AskGoodHours, DAYS_OF_REACTIONS, GoodHour, GoodHours, REACTIONS_NEEDED};
pub use message::{AfterLostAnswer, MAX_OLDER, MESSAGE_KEY, NewMessage, To};
pub use order::{MessageState, STEPS, Step};
pub use owner::OwnerInPerson;
pub use pace::{LetterPace, letter_pace};
pub use purpose::{MarketingProof, ProofIsFor, Purpose, ServiceReason};
pub use reason::{BlockReason, COMPANY_SENTENCE, EntryReason, Level, LiftedBy};
pub use refusals::{
    check_message, entry_not_found, footer_missing, key_in_use, never_lifted, not_approved,
    only_an_owner_lifts, pace_too_high, person_lifts, reminded_already, say_why, sender_not_found,
    too_many_waiting, wrong_entry,
};
pub use send::{
    AskMay, CALL_BYTES, Changed, DeliverySend, FindMessages, FoundMail, FoundMessage, GROUP_LEAST,
    MAX_LOOKED_FOR, MAX_MESSAGES, MAX_WAITING, MayWrite, MessagesOf, NoteReport, PauseMessages,
    QueueMessages, Queued, ReadMessages, StopMessages, WhichMail, holds_the_group,
};
pub use sender::{
    AskComing, AskReady, ComingDay, DeliverySenders, Lacking, ListSenders, MAX_DAYS_AHEAD,
    Measures, PauseReason, Readiness, Sender, SenderFace, SenderState,
};
pub use standing::{MessageStanding, NotSent, WaitReason, Why};
pub use suppression::{
    Addressee, AskBlocks, AskBlocksHere, AskClients, Block, Clients, DeliverySuppression, Standing,
};
pub use wanted::{AskWanted, MAX_WANTED, MessageOwner, OwnedMessage, StillWanted, each_wanted};
