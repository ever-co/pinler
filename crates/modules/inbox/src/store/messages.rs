// SPDX-License-Identifier: Apache-2.0
//! The messages, read. Only `ways/save.rs` writes one.

use std::collections::HashMap;

use ever_pinler_core::id::ContactId;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_inbox_api::{
    AskMessages, MessagePage, SentMessageId, Sorted, ThreadMessage, ThreadMessageId,
};
use ever_pinler_mail_api::MessageId;
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _, Select};
use sha2::{Digest as _, Sha256};
use time::OffsetDateTime;

use super::workspace;
use crate::tables::kinds::{Direction, Way};
use crate::tables::message::Column as C;
use crate::tables::words::Words;
use crate::tables::{message, text};

fn own(txn: &TenantTxn) -> Select<message::Entity> {
    message::Entity::find().filter(C::WorkspaceId.eq(workspace(txn)))
}

/// What a person wrote themselves. An automatic answer is none.
pub(crate) fn is_a_word() -> Condition {
    Condition::all()
        .add(C::Direction.eq(Direction::Theirs))
        .add(C::Automatic.is_null())
}

/// The hash by which a mail is found again by its number.
pub(crate) fn number_hash(number: &MessageId) -> Vec<u8> {
    Sha256::digest(number.as_str().as_bytes()).to_vec()
}

/// How an answer is sorted now.
pub(crate) fn sorted(message: &message::Model) -> Option<Sorted> {
    let class = message.class?.into();
    let sure = message.sure?;
    Some(Sorted { class, sure })
}

/// These messages in any order.
pub(crate) async fn by_ids(
    txn: &TenantTxn,
    ids: impl IntoIterator<Item = Uuid>,
) -> Result<Vec<message::Model>, DbErr> {
    let ids: Vec<Uuid> = ids.into_iter().collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    own(txn).filter(C::Id.is_in(ids)).all(txn.conn()).await
}

/// The message that came under this key.
pub(crate) async fn by_key(txn: &TenantTxn, key: &str) -> Result<Option<message::Model>, DbErr> {
    own(txn).filter(C::Key.eq(key)).one(txn.conn()).await
}

/// The mail of ours with this id in a conversation, or in any.
pub(crate) async fn by_sent(
    txn: &TenantTxn,
    conversation: Option<Uuid>,
    sent: SentMessageId,
) -> Result<Option<message::Model>, DbErr> {
    let here = conversation.map(|id| C::ConversationId.eq(id));
    own(txn)
        .filter(C::SentId.eq(sent.uuid()))
        .filter(Condition::all().add_option(here))
        .one(txn.conn())
        .await
}

/// Whether a conversation holds the mail with this number already.
pub(crate) async fn has_number(
    txn: &TenantTxn,
    conversation: Uuid,
    number: &MessageId,
) -> Result<bool, DbErr> {
    let found = own(txn)
        .filter(C::NumberHash.eq(number_hash(number)))
        .filter(C::ConversationId.eq(conversation))
        .count(txn.conn())
        .await?;
    Ok(found > 0)
}

/// Whether the project holds a mail with this number that one of these ids wrote.
pub(crate) async fn has_theirs(
    txn: &TenantTxn,
    project: ProjectId,
    writer: &[ContactId],
    number: &MessageId,
) -> Result<bool, DbErr> {
    let found = own(txn)
        .filter(C::NumberHash.eq(number_hash(number)))
        .filter(C::ProjectId.eq(project.uuid()))
        .filter(C::WriterId.is_in(writer.iter().map(|id| id.uuid())))
        .count(txn.conn())
        .await?;
    Ok(found > 0)
}

/// Where the mails that kept their words are counted.
#[derive(Debug, Clone, Copy)]
pub(crate) enum KeptWords<'a> {
    /// In one conversation.
    Here(Uuid),
    /// From one address in a project.
    From(ProjectId, &'a Words),
}

/// How many mails kept their words since then, the automatic ones too.
pub(crate) async fn kept_words(
    txn: &TenantTxn,
    which: KeptWords<'_>,
    since: OffsetDateTime,
) -> Result<u64, DbErr> {
    let which = match which {
        KeptWords::Here(conversation) => Condition::all().add(C::ConversationId.eq(conversation)),
        KeptWords::From(project, address) => Condition::all()
            .add(C::ProjectId.eq(project.uuid()))
            .add(C::WrittenFrom.eq(address.0.as_str())),
    };
    own(txn)
        .filter(which)
        .filter(C::Direction.eq(Direction::Theirs))
        .filter(C::Way.is_in([Way::Mailbox, Way::Service]))
        .filter(C::LeftOut.eq(false))
        .filter(C::TakenAt.gt(since))
        .count(txn.conn())
        .await
}

/// When we wrote last in each of these conversations.
pub(crate) async fn last_ours(
    txn: &TenantTxn,
    conversations: impl IntoIterator<Item = Uuid>,
) -> Result<HashMap<Uuid, OffsetDateTime>, DbErr> {
    let found: Vec<(Uuid, Option<OffsetDateTime>)> = own(txn)
        .select_only()
        .column(C::ConversationId)
        .column_as(C::HappenedAt.max(), "last")
        .filter(C::ConversationId.is_in(conversations))
        .filter(C::Direction.eq(Direction::Ours))
        .group_by(C::ConversationId)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let found = found.into_iter();
    Ok(found.filter_map(|(id, last)| Some((id, last?))).collect())
}

/// The mails of ours with these numbers, by the hash of the number.
pub(crate) async fn ours_by_number(
    txn: &TenantTxn,
    numbers: &[MessageId],
) -> Result<HashMap<Vec<u8>, message::Model>, DbErr> {
    if numbers.is_empty() {
        return Ok(HashMap::new());
    }
    let found = own(txn)
        .filter(C::NumberHash.is_in(numbers.iter().map(number_hash)))
        .filter(C::Direction.eq(Direction::Ours))
        .all(txn.conn())
        .await?;
    let found = found.into_iter();
    let by_hash = found.filter_map(|one| Some((one.number_hash.clone()?, one)));
    Ok(by_hash.collect())
}

/// The last mail of ours in a conversation. Somebody who names none answers this one.
pub(crate) async fn last_sent(
    txn: &TenantTxn,
    conversation: Uuid,
) -> Result<Option<message::Model>, DbErr> {
    own(txn)
        .filter(C::ConversationId.eq(conversation))
        .filter(C::SentId.is_not_null())
        .order_by_desc(C::HappenedAt)
        .order_by_desc(C::Id)
        .one(txn.conn())
        .await
}

/// The last thing the person wrote themselves in a conversation.
pub(crate) async fn last_word(
    txn: &TenantTxn,
    conversation: Uuid,
) -> Result<Option<message::Model>, DbErr> {
    own(txn)
        .filter(C::ConversationId.eq(conversation))
        .filter(is_a_word())
        .order_by_desc(C::HappenedAt)
        .order_by_desc(C::Id)
        .one(txn.conn())
        .await
}

/// A page of a conversation, the oldest message first.
pub(crate) async fn page(txn: &TenantTxn, asked: &AskMessages) -> Result<MessagePage, DbErr> {
    let limit = usize::from(asked.limit.max(1));
    let of_conversation = own(txn).filter(C::ConversationId.eq(asked.conversation.uuid()));
    let last = match asked.after {
        Some(id) => {
            let last = of_conversation.clone().filter(C::Id.eq(id.uuid()));
            last.one(txn.conn()).await?
        }
        None => None,
    };
    let after = last.map(|last| {
        let same_time = Condition::all()
            .add(C::HappenedAt.eq(last.happened_at))
            .add(C::Id.gt(last.id));
        Condition::any()
            .add(C::HappenedAt.gt(last.happened_at))
            .add(same_time)
    });
    let mut found = of_conversation
        .filter(Condition::all().add_option(after))
        .order_by_asc(C::HappenedAt)
        .order_by_asc(C::Id)
        .limit(u64::from(asked.limit.max(1)) + 1)
        .all(txn.conn())
        .await?;
    let is_end = found.len() <= limit;
    found.truncate(limit);
    let messages = whole(txn, found).await?;
    let next = messages.last().map(|one| one.id).filter(|_| !is_end);
    Ok(MessagePage { messages, next })
}

/// The messages with their texts as other parts see them, in the same order.
pub(crate) async fn whole(
    txn: &TenantTxn,
    rows: Vec<message::Model>,
) -> Result<Vec<ThreadMessage>, DbErr> {
    let texts = text::Entity::find()
        .filter(text::Column::WorkspaceId.eq(workspace(txn)))
        .filter(text::Column::MessageId.is_in(rows.iter().map(|row| row.id)))
        .all(txn.conn())
        .await?;
    let texts = texts.into_iter().map(|text| (text.message_id, text.text.0));
    let mut texts: HashMap<Uuid, String> = texts.collect();
    let rows = rows.into_iter();
    Ok(rows.map(|row| one(texts.remove(&row.id), row)).collect())
}

/// One message as other parts see it.
pub(crate) fn one(text: Option<String>, row: message::Model) -> ThreadMessage {
    let sorted = sorted(&row);
    let sent = match row.direction {
        Direction::Ours => row.sent_id,
        Direction::Theirs => row.answers_id,
    };
    ThreadMessage {
        id: ThreadMessageId(row.id),
        direction: row.direction.into(),
        at: row.happened_at,
        text,
        sent: sent.map(SentMessageId),
        automatic: row.automatic.map(Into::into),
        sorted,
        noted_by: row.noted_by.map(|by| by.0),
    }
}
