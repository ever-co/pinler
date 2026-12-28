// SPDX-License-Identifier: Apache-2.0
//! A message somebody would like to send to one person.

use std::cmp::Ordering;

use ever_pinler_approvals_api::{Fingerprint, PurposeKind};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::DeclName;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::record::RecordRef;
use ever_pinler_inbox_api::{ConversationId, GroupId, SenderId, SentMessageId};
use ever_pinler_mail_api::MessageId;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_templates_api::{FinishedMessage, Part};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::pace::letter_pace;
use crate::purpose::{Purpose, ServiceReason};
use crate::refusals::{check_message, footer_missing, not_approved, pace_too_high};

/// How many characters the key of a message has at most.
pub const MESSAGE_KEY: usize = 200;

/// How many older mails a message names at most, the newest ones.
pub const MAX_OLDER: usize = 20;

/// Who gets a message.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum To {
    /// A person of the project.
    Contact(ContactId),
    /// The person who presses the button, at their own confirmed address. For [`ServiceReason::TestToMyself`] and for nothing
    /// else.
    WhoActs(Actor),
}

/// What happens when a message was handed over and no answer came back.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum AfterLostAnswer {
    /// It is left as it is when nobody can find out. Better one mail too few than the same one twice.
    #[default]
    Leave,
    /// It goes once more with the same number. For a mail one person waits for, such as the one that asks them to confirm.
    SendAgain,
}

/// A message to one person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NewMessage {
    /// What it is, at most [`MESSAGE_KEY`] characters, such as `subscribers:welcome:<membership>`. One key is one message, for
    /// ever.
    pub key: String,
    /// The project that writes.
    pub project: ProjectId,
    /// The sender it comes from.
    pub sender: SenderId,
    /// Who gets it.
    pub to: To,
    /// What it is for, with what shows that it may be sent.
    pub purpose: Purpose,
    /// What they read.
    pub message: FinishedMessage,
    /// The record it belongs to.
    pub record: RecordRef,
    /// The messages it goes out with. In a group every address gets one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<GroupId>,
    /// It does not go out before this time.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub not_before: Option<OffsetDateTime>,
    /// It does not go out after this time, such as news that are old by then.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub not_after: Option<OffsetDateTime>,
    /// The conversation it goes on. An answer names the one of its proof.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<ConversationId>,
    /// The letter it reminds of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminds_of: Option<SentMessageId>,
    /// The mail it answers, so that a mail program shows both together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<MessageId>,
    /// The mails before that one, the oldest first, at most [`MAX_OLDER`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub older: Vec<MessageId>,
    /// Who is asked right before it goes out whether it is still wanted: a [`MessageOwner`](crate::MessageOwner) some module
    /// declared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<DeclName>,
    /// What happens after a lost answer.
    #[serde(default)]
    pub after_lost_answer: AfterLostAnswer,
}

impl NewMessage {
    /// Whether everything in it keeps its rules, as far as the message itself says. Whoever fills the contract asks this
    /// first, and [`is_approved`](Self::is_approved) once the sender is read.
    pub fn check(&self) -> Answer<Result<(), Problem>> {
        self.check_key()?;
        if let Some(why) = self.contradiction() {
            return Err(CallError::permanent("wrong_message", why));
        }
        let wrong = self.wrong_members();
        if !wrong.is_empty() {
            return Ok(Err(check_message(wrong)));
        }
        Ok(self.keeps_the_rules_of_its_purpose())
    }

    /// Whether a person said yes to exactly this: the text, the person and the sender with this mark. Service mail needs no
    /// yes.
    pub fn is_approved(&self, sender: &Fingerprint) -> Result<(), Problem> {
        let Some(approval) = self.purpose.approval() else {
            return Ok(());
        };
        let covers = match self.to {
            To::Contact(contact) => {
                approval.covers_message(&self.message.parts().mark, contact, sender)
            }
            To::WhoActs(_) => false,
        };
        if covers { Ok(()) } else { Err(not_approved()) }
    }

    /// Whether another message says the same to the same person. Under one key the second one is then the first one. A yes
    /// or a proof may be newer.
    #[must_use]
    pub fn says_the_same_as(&self, other: &Self) -> bool {
        let of = |one: &Self| (one.project, one.to.clone(), one.purpose.kind());
        of(self) == of(other) && self.message == other.message
    }

    /// How large its text is, in bytes.
    #[must_use]
    pub fn bytes(&self) -> usize {
        let parts = self.message.parts();
        let texts = parts.text.iter().chain(&parts.html);
        let bytes = texts.map(|part| match part {
            Part::Ready(ready) => ready.len(),
            Part::Link(_) => 0,
        });
        parts.subject.len() + parts.preview.len() + bytes.sum::<usize>()
    }

    fn check_key(&self) -> Answer<()> {
        let length = self.key.chars().count();
        if (1..=MESSAGE_KEY).contains(&length) {
            return Ok(());
        }
        let log = format!("a key needs 1 to {MESSAGE_KEY} characters, and this one has {length}");
        Err(CallError::permanent("wrong_key", log))
    }

    /// What does not fit together in it. It is a mistake of the caller, so no person reads it.
    fn contradiction(&self) -> Option<&'static str> {
        let kind = self.purpose.kind();
        let is_test = matches!(
            self.purpose,
            Purpose::Service {
                reason: ServiceReason::TestToMyself,
                ..
            }
        );
        let (is_to_whoever_acts, is_in_person) = match &self.to {
            To::WhoActs(actor) => (true, actor.is_in_person()),
            To::Contact(_) => (false, true),
        };
        let conversation = match &self.purpose {
            Purpose::Reply { proof, .. } => Some(proof.conversation()),
            _ => self.conversation,
        };
        let sends_again = self.after_lost_answer == AfterLostAnswer::SendAgain;
        let is_one_of_many = kind.is_a_letter() || self.group.is_some();
        let found = [
            (
                is_test != is_to_whoever_acts,
                "a test to oneself goes to the person who acts, and nothing else does",
            ),
            (!is_in_person, "a program has no address for a test"),
            (
                self.has_the_proof_of_another(),
                "a proof is about the person and the project of its message",
            ),
            (
                !is_test && self.message.parts().footer != kind,
                "the footer of a message is the one of its purpose, and only a test shows another one",
            ),
            (
                sends_again && is_one_of_many,
                "a letter, an answer and a message of a group are never sent again after a lost answer",
            ),
            (
                conversation != self.conversation,
                "an answer goes on the conversation of its proof",
            ),
            (
                self.reminds_of.is_some() && kind != PurposeKind::Outreach,
                "only a letter reminds of a letter",
            ),
            (
                self.older.len() > MAX_OLDER,
                "a message names at most 20 older mails",
            ),
        ];
        found
            .into_iter()
            .find_map(|(is_wrong, why)| is_wrong.then_some(why))
    }

    /// Whether its proof is about another person or counts in another project. A yes can cover many people, so it does not
    /// notice that.
    fn has_the_proof_of_another(&self) -> bool {
        self.purpose.proof_is_for().is_some_and(|about| {
            about.project != self.project || self.to != To::Contact(about.contact)
        })
    }

    fn wrong_members(&self) -> Vec<FieldProblem> {
        let mut wrong = Vec::new();
        let order = self.not_after.zip(self.not_before);
        let order = order.map(|(after, before)| after.cmp(&before));
        if matches!(order, Some(Ordering::Less | Ordering::Equal)) {
            wrong.push(FieldProblem {
                path: "not_after".to_owned(),
                message: "must be later than `not_before`".to_owned(),
            });
        }
        wrong
    }

    fn keeps_the_rules_of_its_purpose(&self) -> Result<(), Problem> {
        let Some(approval) = self.purpose.approval() else {
            return Ok(());
        };
        let kind = self.purpose.kind();
        let covers = approval.covers();
        covers.fits(kind)?;
        let most = letter_pace().letters_a_day;
        let approved = covers.pace.as_ref().and_then(|pace| pace.most_a_day);
        if kind == PurposeKind::Outreach && approved.is_some_and(|approved| approved > most) {
            return Err(pace_too_high(most));
        }
        if kind == PurposeKind::Marketing && !self.message.has_a_way_out() {
            return Err(footer_missing());
        }
        Ok(())
    }
}
