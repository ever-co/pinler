// SPDX-License-Identifier: Apache-2.0
//! The one place that writes a message. It keeps what the message says, moves the turn, and tells the other modules that
//! somebody answered, all in the transaction of the caller.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::id::ContactId;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_inbox_api::{
    AnswerReceived, ConversationId, SentMail, SentMessageId, ThreadMessage, ThreadMessageId,
};
use ever_pinler_mail_api::MessageId;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use time::{Duration, OffsetDateTime};

use super::{Key, OurMail, Said};
use crate::store::{messages, record, workspace};
use crate::tables::kinds::{AutomaticKind, By, ConversationState, Direction, SenderProof, Way};
use crate::tables::words::Words;
use crate::tables::{conversation, message, text};

/// Who wrote a message.
#[derive(Debug, Clone)]
pub(crate) enum Wrote {
    /// We did.
    We {
        /// The mail that went out.
        mail: SentMail,
        /// Whether it answers what they wrote, so that it is their turn now. A letter that began the conversation does not.
        answers: bool,
    },
    /// The person did, or a program of theirs.
    They {
        /// The number of their mail.
        number: Option<MessageId>,
        /// The mail of ours it answers.
        answers: Option<OurMail>,
        automatic: Option<AutomaticKind>,
        /// Who noted it, when it did not come as a mail.
        noted_by: Option<Actor>,
        /// How it came, when it is a mail.
        came: Option<Came>,
    },
}

/// How a mail of theirs came here, and who wrote it as far as anybody can say.
#[derive(Debug, Clone)]
pub(crate) struct Came {
    /// The mailbox or the service it was read in.
    pub(crate) mailbox: Uuid,
    pub(crate) was_spam: bool,
    pub(crate) written_from: Option<Words>,
    /// Who the project knows by that address.
    pub(crate) writer: Option<ContactId>,
    pub(crate) proof: SenderProof,
    /// Whether so many came lately that its words are left out.
    pub(crate) left_out: bool,
}

/// A message that is not here yet.
#[derive(Debug, Clone)]
pub(crate) struct NewMessage {
    pub(crate) wrote: Wrote,
    pub(crate) way: Way,
    pub(crate) at: OffsetDateTime,
    pub(crate) said: Option<Said>,
    pub(crate) key: Option<Key>,
}

/// What came of it.
#[derive(Debug)]
pub(crate) struct Saved {
    pub(crate) conversation: conversation::Model,
    pub(crate) message: ThreadMessage,
}

/// Writes a message into a conversation the caller holds. The caller has looked that it is not there yet.
pub(crate) async fn save(
    cx: &ModuleContext,
    txn: &TenantTxn,
    held: conversation::Model,
    new: NewMessage,
) -> Result<Saved, DbErr> {
    let is_an_answer = matches!(new.wrote, Wrote::We { answers: true, .. });
    let said = new.said.clone();
    let row = message_row(cx, &held, new);
    let message = row.insert(txn.conn()).await?;
    if let Some(said) = &said {
        let row = text::ActiveModel {
            workspace_id: Set(workspace(txn)),
            message_id: Set(message.id),
            subject: Set(said.subject.clone()),
            text: Set(said.text.clone()),
            shortened: Set(said.shortened),
            attachments: Set(said.attachments.clone()),
        };
        let row = text::Entity::insert(row);
        row.exec_without_returning(txn.conn()).await?;
    }
    let conversation = move_turn(txn, held, &message, is_an_answer).await?;
    // Whoever writes in a form has started something new, so nothing that waits for them stops. Of a flood of mails nobody
    // is told more than its beginning.
    let is_an_answer_of_theirs = message.direction == Direction::Theirs && message.way != Way::Form;
    if is_an_answer_of_theirs && !message.left_out {
        let received = received(&conversation, &message)?;
        cx.events().emit(txn, &received).await?;
    }
    Ok(Saved {
        conversation,
        message: messages::one(said.map(|said| said.text.0), message),
    })
}

/// Who wrote a message, as its columns say it.
struct Side {
    direction: Direction,
    number: Option<MessageId>,
    /// The mail of ours: this one, or the one they answer.
    ours: Option<OurMail>,
    sent: Option<Uuid>,
    automatic: Option<AutomaticKind>,
    noted_by: Option<Actor>,
    came: Option<Came>,
}

impl From<Wrote> for Side {
    fn from(wrote: Wrote) -> Self {
        match wrote {
            Wrote::We { mail, .. } => Self {
                direction: Direction::Ours,
                ours: Some(OurMail::from(&mail)),
                sent: Some(mail.id.uuid()),
                number: mail.number,
                automatic: None,
                noted_by: None,
                came: None,
            },
            Wrote::They {
                number,
                answers,
                automatic,
                noted_by,
                came,
            } => Self {
                direction: Direction::Theirs,
                number,
                ours: answers,
                sent: None,
                automatic,
                noted_by,
                came,
            },
        }
    }
}

fn message_row(
    cx: &ModuleContext,
    held: &conversation::Model,
    new: NewMessage,
) -> message::ActiveModel {
    let side = Side::from(new.wrote);
    let (direction, ours, came) = (side.direction, side.ours, side.came);
    let now = cx.now();
    // A program can write any date into a mail. One that lies ahead would stay the newest for good.
    let at = match direction {
        Direction::Ours => new.at,
        Direction::Theirs => new.at.min(now),
    };
    let answers = ours.as_ref().filter(|_| direction == Direction::Theirs);
    let answers = answers.map(|mail| mail.id.uuid());
    let (sender, group, version) = ours.map_or((None, None, None), |mail| {
        (mail.sender, mail.group, mail.version)
    });
    let (version_module, version_kind, version_id) = match version {
        Some((module, kind, id)) => (Some(module), Some(kind), Some(id)),
        None => (None, None, None),
    };
    let (key, key_content) = match new.key {
        Some(key) => (Some(key.name), Some(key.content)),
        None => (None, None),
    };
    message::ActiveModel {
        workspace_id: Set(held.workspace_id),
        id: Set(cx.ids().next()),
        conversation_id: Set(held.id),
        project_id: Set(held.project_id),
        contact_id: Set(held.contact_id),
        direction: Set(direction),
        way: Set(new.way),
        mailbox_id: Set(came.as_ref().map(|came| came.mailbox)),
        was_spam: Set(came.as_ref().is_some_and(|came| came.was_spam)),
        writer_id: Set(came
            .as_ref()
            .and_then(|came| came.writer.map(ContactId::uuid))),
        sender_proof: Set(came.as_ref().map(|came| came.proof)),
        left_out: Set(came.as_ref().is_some_and(|came| came.left_out)),
        written_from: Set(came.and_then(|came| came.written_from)),
        happened_at: Set(at),
        taken_at: Set(now),
        number_hash: Set(side.number.as_ref().map(messages::number_hash)),
        mail_number: Set(side.number.map(|number| number.as_str().to_owned())),
        sent_id: Set(side.sent),
        answers_id: Set(answers),
        sender_id: Set(sender),
        group_id: Set(group),
        version_module: Set(version_module),
        version_kind: Set(version_kind),
        version_id: Set(version_id),
        automatic: Set(side.automatic),
        class: Set(None),
        sure: Set(None),
        sorted_by: Set(None),
        noted_by: Set(side.noted_by.map(By)),
        key: Set(key),
        key_content: Set(key_content),
    }
}

/// Whether the team is told now that the words of a flood are left out. Once in a day is enough.
fn is_told(held: &conversation::Model, message: &message::Model) -> bool {
    let is_news = |told: OffsetDateTime| message.taken_at - told >= Duration::DAY;
    message.left_out && held.flooded_at.is_none_or(is_news)
}

/// Whose turn it is after this message. What a program wrote moves nothing.
async fn move_turn(
    txn: &TenantTxn,
    held: conversation::Model,
    message: &message::Model,
    is_an_answer: bool,
) -> Result<conversation::Model, DbErr> {
    let is_a_word = message.direction == Direction::Theirs && message.automatic.is_none();
    let (state, turn) = (held.state, held.turn);
    let last_at = held.last_at.max(message.happened_at);
    let is_told = is_told(&held, message);
    let mut next = conversation::ActiveModel::from(held);
    next.turn = Set(turn.saturating_add(1));
    next.last_at = Set(last_at);
    if is_told {
        let conversation = message.conversation_id;
        tracing::warn!(%conversation, "So many mails came in a day that the words of the next ones are left out.");
        next.flooded_at = Set(Some(message.taken_at));
    }
    if is_a_word {
        // It waits since the first word nobody answered.
        if state != ConversationState::Yours {
            next.waits_since = Set(Some(message.happened_at));
        }
        next.state = Set(ConversationState::Yours);
        next.later_until = Set(None);
        let last = messages::last_word(txn, message.conversation_id).await?;
        next.last_word_id = Set(last.map(|word| word.id));
    } else if is_an_answer {
        next.state = Set(ConversationState::Theirs);
        next.waits_since = Set(None);
        next.later_until = Set(None);
    }
    next.update(txn.conn()).await
}

/// Nobody waits here any more: we answered with a mail this conversation holds already.
pub(crate) async fn answered(
    txn: &TenantTxn,
    held: conversation::Model,
) -> Result<conversation::Model, DbErr> {
    let turn = held.turn;
    let mut next = conversation::ActiveModel::from(held);
    next.turn = Set(turn.saturating_add(1));
    next.state = Set(ConversationState::Theirs);
    next.waits_since = Set(None);
    next.later_until = Set(None);
    next.update(txn.conn()).await
}

fn received(
    conversation: &conversation::Model,
    message: &message::Model,
) -> Result<AnswerReceived, DbErr> {
    let (module, kind) = (&conversation.record_module, &conversation.record_kind);
    Ok(AnswerReceived {
        conversation_id: ConversationId(conversation.id),
        message_id: ThreadMessageId(message.id),
        project_id: ProjectId(conversation.project_id),
        contact_id: ContactId(conversation.contact_id),
        record: record(module, kind, conversation.record_id)?,
        answers: message.answers_id.map(SentMessageId),
        automatic: message.automatic.is_some(),
    })
}
