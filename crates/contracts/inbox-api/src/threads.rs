// SPDX-License-Identifier: Apache-2.0
//! The service `inbox.threads@1`.

use std::fmt;

use ever_pinler_connections_api::AccountId;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::language::Language;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::record::RecordRef;
use ever_pinler_mail_api::Address;
use ever_pinler_mailbox_api::IncomingMail;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::answers::{Answers, AskAnswers, AskCoverage, Coverage, MAX_ABOUT, MAX_SENDERS};
use crate::conversation::{Conversation, ConversationId};
use crate::message::{TEXT_BYTES, TITLE_LENGTH, ThreadMessage, ThreadMessageId};
use crate::proof::{NoReply, ReplyProof};
use crate::refusals::check_message;
use crate::sent::{SenderId, SentMail, SentMessageId};

/// How many conversations one call names at most.
pub const MAX_CONVERSATIONS: usize = 50;

/// How many conversations of one record are answered at most, the ones with the newest message first.
pub const MAX_OF_A_RECORD: usize = 200;

/// How many messages a page has at most.
pub const MAX_PAGE: u16 = 100;

/// How many proofs one call names at most.
pub const MAX_PROOFS: usize = 500;

/// How many messages one call asks reply addresses for at most.
pub const MAX_SENT: usize = 100;

/// How many characters a key has at most.
pub const KEY_LENGTH: usize = 200;

/// Mail went out to a person, and an answer to it belongs into one conversation. Printing it shows no word of it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OpenConversation {
    /// The project.
    pub project: ProjectId,
    /// The person.
    pub contact: ContactId,
    /// The record it is about. This record and this person have one conversation, so a second call answers the first one.
    pub record: RecordRef,
    /// What it is about, in words for the team, at most [`TITLE_LENGTH`] characters.
    pub title: String,
    /// The mail that went out.
    pub sent: SentMail,
    /// What it says, when the conversation should show it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl fmt::Debug for OpenConversation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = formatter.debug_struct("OpenConversation");
        shown.field("project", &self.project);
        shown.field("contact", &self.contact);
        shown.field("record", &self.record);
        shown.field("sent", &self.sent);
        shown.finish_non_exhaustive()
    }
}

/// A message that is added to a conversation. Printing it shows no word of it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AddedMessage {
    /// We wrote again.
    Ours {
        /// The mail that went out.
        sent: SentMail,
        /// What it says.
        text: String,
    },
    /// The person said something in another way: by telephone, on a fair.
    Theirs {
        /// What they said.
        text: String,
        /// When.
        #[serde(with = "time::serde::rfc3339")]
        #[schemars(with = "String", extend("format" = "date-time"))]
        at: OffsetDateTime,
        /// Who notes it.
        noted_by: Actor,
    },
}

impl fmt::Debug for AddedMessage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ours { sent, .. } => {
                let mut shown = formatter.debug_struct("Ours");
                shown.field("sent", sent).finish_non_exhaustive()
            }
            Self::Theirs { at, noted_by, .. } => {
                let mut shown = formatter.debug_struct("Theirs");
                shown.field("at", at).field("noted_by", noted_by);
                shown.finish_non_exhaustive()
            }
        }
    }
}

/// Something more was said in a conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AddMessage {
    /// What this message is called, at most [`KEY_LENGTH`] characters. The same key is the same message.
    pub key: String,
    /// The project.
    pub project: ProjectId,
    /// The conversation.
    pub conversation: ConversationId,
    /// The message.
    pub message: AddedMessage,
}

/// Which conversations are wanted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WhichConversations {
    /// These, at most [`MAX_CONVERSATIONS`]. What is not there is left out.
    These(Vec<ConversationId>),
    /// The ones about a record, at most [`MAX_OF_A_RECORD`], the newest message first.
    About(RecordRef),
}

/// Conversations that are wanted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReadConversations {
    /// The project.
    pub project: ProjectId,
    /// Which ones.
    pub which: WhichConversations,
}

/// A page of messages that is wanted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskMessages {
    /// The project.
    pub project: ProjectId,
    /// The conversation.
    pub conversation: ConversationId,
    /// The last message of the page before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<ThreadMessageId>,
    /// How many at most, up to [`MAX_PAGE`].
    pub limit: u16,
}

/// A page of messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MessagePage {
    /// The messages, the oldest first.
    pub messages: Vec<ThreadMessage>,
    /// Where the next page goes on. Left out on the last one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<ThreadMessageId>,
}

/// Somebody would like to answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskReplyProof {
    /// The project.
    pub project: ProjectId,
    /// The conversation.
    pub conversation: ConversationId,
}

/// Proofs somebody holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StillHold {
    /// The proofs, at most [`MAX_PROOFS`].
    pub proofs: Vec<ReplyProof>,
}

/// Somebody wrote without a mail, in a form, and waits for an answer. Printing it shows no word of it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StartFrom {
    /// What this start is called, at most [`KEY_LENGTH`] characters. The same key is the same start.
    pub key: String,
    /// The project.
    pub project: ProjectId,
    /// The person.
    pub contact: ContactId,
    /// The record they wrote to, such as the form.
    pub record: RecordRef,
    /// What it is about, in words for the team, at most [`TITLE_LENGTH`] characters.
    pub title: String,
    /// What they wrote.
    pub text: String,
    /// The language they wrote it in, when it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    /// When.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
}

impl fmt::Debug for StartFrom {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = formatter.debug_struct("StartFrom");
        shown.field("key", &self.key);
        shown.field("project", &self.project);
        shown.field("contact", &self.contact);
        shown.field("record", &self.record);
        shown.field("at", &self.at);
        shown.finish_non_exhaustive()
    }
}

/// The conversation that began, with the right to answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Started {
    /// The conversation.
    pub conversation: Conversation,
    /// The proof.
    pub proof: ReplyProof,
}

/// Messages about to go out, whose answers should find back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskReplyAddresses {
    /// The project.
    pub project: ProjectId,
    /// The sender they go out from.
    pub sender: SenderId,
    /// The messages, at most [`MAX_SENT`].
    pub messages: Vec<SentMessageId>,
}

/// A mail that came in through a mail service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TakeIn {
    /// What this mail is called at the service, at most [`KEY_LENGTH`] characters. The same key is the same mail.
    pub key: String,
    /// The account it came through. The same key at another account is another mail.
    pub account: AccountId,
    /// The mail.
    pub mail: IncomingMail,
}

/// What became of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TakenIn {
    /// It belongs to a conversation, or it was a report about a mail of ours.
    Taken,
    /// It answers nothing of ours. Nothing of it was kept.
    NotOurs,
}

/// Collects everything that is wrong with an input.
#[derive(Default)]
struct Wrong(Vec<FieldProblem>);

impl Wrong {
    fn add(&mut self, path: &str, message: String) {
        let path = path.to_owned();
        self.0.push(FieldProblem { path, message });
    }

    fn title(&mut self, title: &str) {
        if title.trim().is_empty() || title.chars().any(char::is_control) {
            self.add("title", "must be one line of text".to_owned());
        }
        if title.chars().count() > TITLE_LENGTH {
            self.add(
                "title",
                format!("must be at most {TITLE_LENGTH} characters"),
            );
        }
    }

    fn text(&mut self, path: &str, text: &str) {
        if text.trim().is_empty() {
            self.add(path, "must say something".to_owned());
        }
        if text.len() > TEXT_BYTES {
            self.add(path, "must be at most 200 KB".to_owned());
        }
    }

    fn finish(self) -> Result<(), Problem> {
        if self.0.is_empty() {
            return Ok(());
        }
        Err(check_message(self.0))
    }
}

fn check_key(key: &str) -> Answer<()> {
    let length = key.chars().count();
    if (1..=KEY_LENGTH).contains(&length) {
        return Ok(());
    }
    let log = format!("a key needs 1 to {KEY_LENGTH} characters, and this one has {length}");
    Err(CallError::permanent("wrong_key", log))
}

/// Refuses a call that names more than it may. It is a mistake of the caller, so no person reads it.
fn at_most(count: usize, most: usize) -> Answer<()> {
    if count <= most {
        return Ok(());
    }
    let log = format!("{count} in one call, at most {most} are answered");
    Err(CallError::permanent("too_many", log))
}

impl OpenConversation {
    /// Whether everything in it keeps its rules. Whoever fills the contract asks this first.
    pub fn check(&self) -> Result<(), Problem> {
        let mut wrong = Wrong::default();
        wrong.title(&self.title);
        if let Some(text) = &self.text {
            wrong.text("text", text);
        }
        wrong.finish()
    }
}

impl AddMessage {
    /// Whether everything in it keeps its rules. Whoever fills the contract asks this first.
    pub fn check(&self) -> Answer<Result<(), Problem>> {
        check_key(&self.key)?;
        let (AddedMessage::Ours { text, .. } | AddedMessage::Theirs { text, .. }) = &self.message;
        let mut wrong = Wrong::default();
        wrong.text("message.text", text);
        Ok(wrong.finish())
    }
}

impl StartFrom {
    /// Whether everything in it keeps its rules. Whoever fills the contract asks this first.
    pub fn check(&self) -> Answer<Result<(), Problem>> {
        check_key(&self.key)?;
        let mut wrong = Wrong::default();
        wrong.title(&self.title);
        wrong.text("text", &self.text);
        Ok(wrong.finish())
    }
}

impl ReadConversations {
    /// Whether it names no more than it may. Whoever fills the contract asks this first, here and below.
    pub fn check(&self) -> Answer<()> {
        match &self.which {
            WhichConversations::These(ids) => at_most(ids.len(), MAX_CONVERSATIONS),
            WhichConversations::About(_) => Ok(()),
        }
    }
}

impl AskMessages {
    /// Whether it asks for no more than it may.
    pub fn check(&self) -> Answer<()> {
        at_most(usize::from(self.limit), usize::from(MAX_PAGE))
    }
}

impl StillHold {
    /// Whether it names no more than it may.
    pub fn check(&self) -> Answer<()> {
        at_most(self.proofs.len(), MAX_PROOFS)
    }
}

impl AskReplyAddresses {
    /// Whether it names no more than it may.
    pub fn check(&self) -> Answer<()> {
        at_most(self.messages.len(), MAX_SENT)
    }
}

impl AskAnswers {
    /// Whether it asks about no more than it may.
    pub fn check(&self) -> Answer<()> {
        at_most(self.about.len(), MAX_ABOUT)
    }
}

impl AskCoverage {
    /// Whether it names no more than it may.
    pub fn check(&self) -> Answer<()> {
        at_most(self.senders.len(), MAX_SENDERS)
    }
}

impl TakeIn {
    /// Whether its key can be kept.
    pub fn check(&self) -> Answer<()> {
        check_key(&self.key)
    }
}

contract! {
    /// The conversations of a project with people.
    pub trait InboxThreads = "inbox.threads" @ 1, Service {
        /// The conversation of a record with a person. The first call begins it with the mail that went out, and a later
        /// one adds its mail to it. Somebody the project does not know, or who was erased, has none:
        /// [`unknown_person`](crate::unknown_person).
        fn open(in transaction, OpenConversation) -> Result<Conversation, Problem> as "open", resend Safe;
        /// Adds a mail of ours, or something the person said in another way.
        fn add(in transaction, AddMessage) -> Result<ThreadMessage, Problem> as "add", resend Safe;
        /// Conversations without their texts. One that is not there, or belongs to another project, is left out.
        fn read(ReadConversations) -> Vec<Conversation> as "read", resend Safe;
        /// The messages of a conversation, page by page.
        fn messages(AskMessages) -> Result<MessagePage, Problem> as "messages", resend Safe;
        /// The right to answer, while the person wrote and did not say "never again" last. After one, only a mail from
        /// their own address, which their server says is genuine, gives it back.
        fn reply_proof(AskReplyProof) -> Result<ReplyProof, Problem> as "reply-proof", resend Safe;
        /// For each of these proofs, in their order, nothing while it holds, or the reason why it does no more. A proof
        /// that nobody issued holds for nobody. `delivery` asks this right before a send.
        fn still_holds(StillHold) -> Vec<Option<NoReply>> as "still-holds", resend Safe;
        /// Begins a conversation with what somebody wrote in a form, or adds it to the one they have about this record. It is
        /// refused for somebody the project does not know, and after a "never again": a form does not say who fills it in.
        fn start_from(in transaction, StartFrom) -> Result<Started, Problem> as "start-from", resend Safe;
        /// For each of these messages, in their order, the address its answers should go to, or nothing where the
        /// address of the sender itself is the right one. `delivery` asks when it queues a message.
        fn reply_addresses(AskReplyAddresses) -> Vec<Option<Address>> as "reply-addresses", resend Safe;
        /// For each thing that is asked about, in their order, how many people answered it.
        fn answers(AskAnswers) -> Vec<Answers> as "answers", resend Safe;
        /// For each of these senders, in their order, when the answers to it were read.
        fn coverage(AskCoverage) -> Vec<Coverage> as "coverage", resend Safe;
        /// Takes in a mail. Only `delivery` calls it, for the services that hand over mails. The answer finds its
        /// conversation by the number of the mail it answers, then by a signed address, then by the address of whoever
        /// wrote it. A mail that belongs to a project the account is not read for is not ours, and so is every mail while
        /// the account is paused.
        fn take_in(TakeIn) -> TakenIn as "take-in", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use ever_pinler_core::name::{ModuleId, RecordKind};
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn every_method_says_whether_it_is_asked_again() {
        let operations = <dyn InboxThreads as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [
            ("open", Resend::Safe, true),
            ("add", Resend::Safe, true),
            ("read", Resend::Safe, false),
            ("messages", Resend::Safe, false),
            ("reply-proof", Resend::Safe, false),
            ("still-holds", Resend::Safe, false),
            ("start-from", Resend::Safe, true),
            ("reply-addresses", Resend::Safe, false),
            ("answers", Resend::Safe, false),
            ("coverage", Resend::Safe, false),
            ("take-in", Resend::Safe, false),
        ];
        assert_eq!(marks, expected);
        let name = <dyn InboxThreads as Contract>::CONTRACT.to_string();
        assert_eq!(name, "inbox.threads@1");
    }

    fn start(title: &str, text: &str) -> StartFrom {
        let (module, kind) = (
            ModuleId::from_static("forms"),
            RecordKind::from_static("form"),
        );
        StartFrom {
            key: "forms:answer:1".to_owned(),
            project: ProjectId(Uuid::nil()),
            contact: ContactId(Uuid::nil()),
            record: RecordRef::new(module, kind, Uuid::nil()),
            title: title.to_owned(),
            text: text.to_owned(),
            language: None,
            at: datetime!(2026-03-02 09:00 UTC),
        }
    }

    fn paths(start: &StartFrom) -> Vec<String> {
        let refused = start.check().expect("an answer").expect_err("a refusal");
        assert_eq!(refused.message, "Check the message.");
        refused.errors.into_iter().map(|one| one.path).collect()
    }

    /// What is printed can end in a log, and what somebody wrote never does.
    #[test]
    fn printing_shows_no_word() {
        let start = start("SECRET", "SECRET");
        let sent = SentMail {
            id: SentMessageId(Uuid::nil()),
            number: None,
            sender: SenderId(Uuid::nil()),
            group: None,
            version: None,
            at: start.at,
        };
        let open = OpenConversation {
            project: start.project,
            contact: start.contact,
            record: start.record.clone(),
            title: "SECRET".to_owned(),
            sent: sent.clone(),
            text: Some("SECRET".to_owned()),
        };
        let (at, noted_by) = (start.at, Actor::LocalOwner);
        let text = || "SECRET".to_owned();
        let ours = AddedMessage::Ours { sent, text: text() };
        let theirs = AddedMessage::Theirs {
            text: text(),
            at,
            noted_by,
        };
        for shown in [
            format!("{start:?}"),
            format!("{open:?}"),
            format!("{ours:?}"),
            format!("{theirs:?}"),
        ] {
            assert!(!shown.contains("SECRET"), "{shown}");
            assert!(shown.contains("2026"), "it still says something: {shown}");
        }
    }

    #[test]
    fn a_message_says_something_and_a_title_is_one_line() {
        let good = start("Ask for a demo", "Can you show it to me?");
        assert_eq!(good.check(), Ok(Ok(())));
        assert_eq!(paths(&start("Two\nlines", " ")), ["title", "text"]);
        let long = start(&"x".repeat(TITLE_LENGTH + 1), &"x".repeat(TEXT_BYTES + 1));
        assert_eq!(paths(&long), ["title", "text"]);
        let without_a_key = StartFrom {
            key: String::new(),
            ..good
        };
        let error = without_a_key.check().expect_err("a mistake");
        assert_eq!(error.code, "wrong_key");
        assert!(at_most(MAX_PROOFS, MAX_PROOFS).is_ok());
        assert!(at_most(MAX_PROOFS + 1, MAX_PROOFS).is_err());
    }
}
