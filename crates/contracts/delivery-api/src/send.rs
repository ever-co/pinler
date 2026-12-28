// SPDX-License-Identifier: Apache-2.0
//! The service `delivery.send@1`.

use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError, Nothing};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::record::RecordRef;
use ever_pinler_inbox_api::{ConversationId, GroupId, SenderId, SentMail, SentMessageId};
use ever_pinler_mail_api::{Address, MessageId};
use ever_pinler_people_api::OutreachProof;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::{AudienceId, ConsentProof, at_most_500};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::message::NewMessage;
use crate::refusals::check_message;
use crate::standing::MessageStanding;
use crate::suppression::Block;

/// How many messages one call queues or reads at most.
pub const MAX_MESSAGES: usize = 100;

/// How large the texts of one call are together at most, in bytes.
pub const CALL_BYTES: usize = 8 * 1024 * 1024;

/// How many messages wait in one workspace at most.
pub const MAX_WAITING: u32 = 200_000;

/// How many mails one call looks for at most.
pub const MAX_LOOKED_FOR: usize = 200;

/// From how many messages of a group that were tried on their failures say something.
pub const GROUP_LEAST: u32 = 20;

/// Whether the rest of a group is held: more than 5 of 100 of the ones that were tried came back or were refused.
#[must_use]
pub const fn holds_the_group(tried: u32, failed: u32) -> bool {
    tried >= GROUP_LEAST && failed as u64 * 100 > tried as u64 * 5
}

/// Messages somebody would like to send.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct QueueMessages {
    /// The messages, at most [`MAX_MESSAGES`] and [`CALL_BYTES`].
    pub messages: Vec<NewMessage>,
}

/// A message that is queued.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Queued {
    /// Whether it was there before: its key was, or its group already has a message for this address.
    pub was_there: bool,
    /// Where it is now. What is on the list "do not write" is blocked at once, and the reason is for the team. A public page
    /// never repeats it: anybody can type an address there, and would learn who is known here.
    pub standing: MessageStanding,
}

/// People somebody would like to write to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskMay {
    /// The project that writes.
    pub project: ProjectId,
    /// The people, at most 500.
    pub contacts: Vec<ContactId>,
    /// The audience it writes to. Marketing needs one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<AudienceId>,
    /// What for: [`PurposeKind::Marketing`] or [`PurposeKind::Outreach`]. Service mail and an answer follow from what the
    /// person did, so nobody asks about them here.
    pub purpose: PurposeKind,
    /// The sender, when it is chosen already. The countries it writes letters to are its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender: Option<SenderId>,
}

/// Whether somebody may be written to, and what shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum MayWrite {
    /// They joined the audience.
    Subscribed(ConsentProof),
    /// They are a customer, so a letter to them is expected.
    Customer(OutreachProof),
    /// One letter, and one reminder.
    OneLetter(OutreachProof),
    /// Nothing. Every reason, the furthest level first, and never which other project one comes from.
    DoNotWrite(Vec<Block>),
}

/// Messages somebody would like to see.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadMessages {
    /// The project.
    pub project: ProjectId,
    /// The messages, at most [`MAX_MESSAGES`].
    pub messages: Vec<SentMessageId>,
}

/// Messages that go together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum MessagesOf {
    /// The ones of a group.
    Group(GroupId),
    /// The ones of these records, at most 500.
    Records(Vec<RecordRef>),
    /// The ones to a person.
    Contact(ContactId),
}

/// Messages that should not go out any more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StopMessages {
    /// The project.
    pub project: ProjectId,
    /// Which ones.
    pub which: MessagesOf,
    /// Why, one sentence for whoever looks at them later. Up to 500 characters.
    pub why: String,
    /// Who stops them.
    pub actor: Actor,
}

/// Messages that pause, or go on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PauseMessages {
    /// The project.
    pub project: ProjectId,
    /// Which ones. A pause belongs to a group or to a record. One of a person would hold back what they wait for.
    pub which: MessagesOf,
    /// Who pauses them, or lets them go on.
    pub actor: Actor,
}

/// How many messages a call changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Changed {
    /// How many.
    pub messages: u64,
}

/// A mail that may be ours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WhichMail {
    /// The one that carries this number. An answer names it.
    Number(MessageId),
    /// This message. Its id stands in the signed address an answer goes to.
    Message(SentMessageId),
}

/// Mails that may be ours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FindMessages {
    /// The mails, at most [`MAX_LOOKED_FOR`].
    pub mails: Vec<WhichMail>,
}

/// What was found of a mail that may be ours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FoundMail {
    /// It is one of this workspace.
    Ours(Box<FoundMessage>),
    /// It is not, or it did not leave.
    NotOurs,
    /// Nobody can say it yet: a mail of this workspace is with a service that gives numbers of its own, and has not said
    /// which. Whoever asks asks again in 10 and in 30 minutes. It is no [`NotOurs`](Self::NotOurs): the answer to that mail
    /// would be lost for good.
    NotKnownYet,
}

impl FoundMail {
    /// The message, when it is one of this workspace.
    #[must_use]
    pub fn ours(&self) -> Option<&FoundMessage> {
        match self {
            Self::Ours(message) => Some(message),
            Self::NotOurs | Self::NotKnownYet => None,
        }
    }
}

/// A mail of ours. Printing it shows no word of it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FoundMessage {
    /// The project that wrote it.
    pub project: ProjectId,
    /// Who got it. Nothing for a test to oneself, and once the person was erased.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactId>,
    /// The record it belongs to.
    pub record: RecordRef,
    /// The conversation it goes on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<ConversationId>,
    /// What it was sent for.
    pub purpose: PurposeKind,
    /// Its subject.
    pub subject: String,
    /// What it says, as long as it is kept. The team reads it, so it never holds the address of a link by which whoever has
    /// it acts as the person or leaves the list for them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The mail.
    pub mail: SentMail,
}

impl std::fmt::Debug for FoundMessage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut shown = formatter.debug_struct("FoundMessage");
        shown.field("project", &self.project);
        shown.field("contact", &self.contact);
        shown.field("record", &self.record);
        shown.field("conversation", &self.conversation);
        shown.field("purpose", &self.purpose);
        shown.field("mail", &self.mail);
        shown.finish_non_exhaustive()
    }
}

/// A mail server wrote back that a mail did not arrive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NoteReport {
    /// The number of the mail it is about.
    pub number: MessageId,
    /// The address it is about.
    pub address: Address,
    /// Whether the address takes no mail at all. Else the mail did not arrive this time.
    pub for_good: bool,
    /// The number of the reason, such as `5.1.1`, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// When the report was written.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
}

/// Refuses a call that names more than it may. It is a mistake of the caller, so no person reads it.
fn at_most(count: usize, most: usize) -> Answer<()> {
    if count <= most {
        return Ok(());
    }
    let log = format!("{count} in one call, at most {most} are answered");
    Err(CallError::permanent("too_many", log))
}

fn wrong_call(why: &'static str) -> CallError {
    CallError::permanent("wrong_call", why)
}

impl QueueMessages {
    /// Whether every message keeps its rules, and all of them fit into one call. Whoever fills the contract asks this first,
    /// here and below. One wrong message refuses the whole call.
    pub fn check(&self) -> Answer<Result<(), Problem>> {
        at_most(self.messages.len(), MAX_MESSAGES)?;
        let bytes: usize = self.messages.iter().map(NewMessage::bytes).sum();
        if bytes > CALL_BYTES {
            let path = "messages".to_owned();
            let message = "must be at most 8 MB together".to_owned();
            return Ok(Err(check_message(vec![FieldProblem { path, message }])));
        }
        for (index, message) in self.messages.iter().enumerate() {
            if let Err(mut refused) = message.check()? {
                for one in &mut refused.errors {
                    one.path = format!("messages.{index}.{}", one.path);
                }
                return Ok(Err(refused));
            }
        }
        Ok(Ok(()))
    }
}

impl AskMay {
    /// Whether it asks about no more than it may, and for a purpose that has an answer.
    pub fn check(&self) -> Answer<()> {
        at_most_500(self.contacts.len())?;
        match self.purpose {
            PurposeKind::Outreach => Ok(()),
            PurposeKind::Marketing if self.audience.is_some() => Ok(()),
            PurposeKind::Marketing => Err(wrong_call("marketing goes to an audience")),
            PurposeKind::Service | PurposeKind::Reply => Err(wrong_call(
                "service mail and an answer follow from what the person did",
            )),
        }
    }
}

impl ReadMessages {
    /// Whether it names no more than it may.
    pub fn check(&self) -> Answer<()> {
        at_most(self.messages.len(), MAX_MESSAGES)
    }
}

impl MessagesOf {
    fn check(&self) -> Answer<()> {
        match self {
            Self::Records(records) => at_most(records.len(), 500),
            Self::Group(_) | Self::Contact(_) => Ok(()),
        }
    }
}

impl StopMessages {
    /// Whether it names no more than it may, and says why.
    pub fn check(&self) -> Answer<()> {
        self.which.check()?;
        let length = self.why.trim().chars().count();
        if (1..=500).contains(&length) {
            return Ok(());
        }
        Err(wrong_call(
            "whoever stops a message says why, in 1 to 500 characters",
        ))
    }
}

impl PauseMessages {
    /// Whether it names no more than it may, and no person.
    pub fn check(&self) -> Answer<()> {
        if matches!(self.which, MessagesOf::Contact(_)) {
            return Err(wrong_call("a pause belongs to a group or to records"));
        }
        self.which.check()
    }
}

impl FindMessages {
    /// Whether it names no more than it may.
    pub fn check(&self) -> Answer<()> {
        at_most(self.mails.len(), MAX_LOOKED_FOR)
    }
}

contract! {
    /// The one way a mail to a person leaves.
    pub trait DeliverySend = "delivery.send" @ 1, Service {
        /// Queues messages, in their order, once for each key, and asks the list "do not write" at once. Every step is asked
        /// again right before the send. One wrong message refuses the whole call.
        fn queue(in transaction, QueueMessages) -> Result<Vec<Queued>, Problem> as "queue", resend Safe;
        /// For each of these people, in their order, whether they may be written to. It queues nothing and uses no place of a
        /// day.
        fn may(AskMay) -> Vec<MayWrite> as "may", resend Safe;
        /// Where these messages are. One that is not there, or belongs to another project, is left out.
        fn read(ReadMessages) -> Vec<MessageStanding> as "read", resend Safe;
        /// Stops what has not left. A message in hand is not called back, and nothing starts a stopped one again.
        fn stop(in transaction, StopMessages) -> Changed as "stop", resend Safe;
        /// Pauses what has not left. It keeps its key and gives no place away.
        fn hold(in transaction, PauseMessages) -> Changed as "hold", resend Safe;
        /// Lets go on what was paused, also a group that was held because too many of it failed.
        fn release(in transaction, PauseMessages) -> Changed as "release", resend Safe;
        /// For each of these, in their order, whether it is a mail of ours that went out, and which one. Only `inbox` calls
        /// it.
        fn find(FindMessages) -> Vec<FoundMail> as "find", resend Safe;
        /// Notes that a mail did not arrive, from a report that came as a mail. A number that is not ours changes nothing.
        /// Only `inbox` calls it.
        fn note_report(in transaction, NoteReport) -> Nothing as "note-report", resend Safe;
    }
}
