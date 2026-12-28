// SPDX-License-Identifier: Apache-2.0
//! The conversations, their messages, what those say and how they were sorted.

use ever_pinler_db::{DbErr, create_workspace_table};
use sea_orm::sea_query::{
    ConditionalStatement as _, Expr, ExprTrait as _, ForeignKey, ForeignKeyAction, Index, Table,
};
use sea_orm_migration::schema::{
    blob_null, boolean, boolean_null, date_null, integer, json_binary_null, text, text_null,
    timestamp_with_time_zone, timestamp_with_time_zone_null, uuid, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use super::limit;
use crate::tables::{conversation, message, sorting, text as words};

pub(super) struct CreateConversations;

impl MigrationName for CreateConversations {
    fn name(&self) -> &'static str {
        "m0001_conversations"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateConversations {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_conversations(manager).await?;
        create_messages(manager).await?;
        create_texts(manager).await?;
        create_sortings(manager).await
    }
}

const CLASSES: &str = "class IN ('interested', 'not-now', 'not-interested', 'never-again', 'away', 'wrong-person', 'question', 'other')";

async fn create_conversations(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use conversation::Column as C;
    let conversations = Table::create()
        .table(conversation::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(uuid(C::ContactId))
        .col(text(C::RecordModule))
        .col(text(C::RecordKind))
        .col(uuid(C::RecordId))
        .col(text(C::Kind))
        .col(text(C::Title))
        .col(text(C::State))
        .col(timestamp_with_time_zone_null(C::LaterUntil))
        .col(uuid_null(C::GivenTo))
        .col(timestamp_with_time_zone_null(C::WaitsSince))
        .col(date_null(C::AwayUntil))
        .col(timestamp_with_time_zone(C::LastAt))
        .col(uuid_null(C::LastWordId))
        .col(integer(C::Turn))
        .col(timestamp_with_time_zone(C::CreatedAt))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .check(limit(
            "inbox_conversations_kind",
            "kind IN ('mail', 'form')",
        ))
        .check(limit(
            "inbox_conversations_title",
            "length(title) BETWEEN 1 AND 300",
        ))
        .check(limit(
            "inbox_conversations_state",
            "state IN ('yours', 'theirs', 'later', 'done')",
        ))
        .check(limit(
            "inbox_conversations_later",
            "(state = 'later') = (later_until IS NOT NULL)",
        ))
        .check(limit(
            "inbox_conversations_waits",
            "state <> 'yours' OR waits_since IS NOT NULL",
        ))
        .to_owned();
    create_workspace_table(manager, conversations).await?;
    let one_a_record = Index::create()
        .name("inbox_conversations_one_a_record")
        .table(conversation::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::RecordId)
        .col(C::ContactId)
        .col(C::RecordKind)
        .col(C::RecordModule)
        .unique()
        .to_owned();
    manager.create_index(one_a_record).await?;
    let by_state = Index::create()
        .name("inbox_conversations_by_state")
        .table(conversation::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::State)
        .col(C::LastAt)
        .to_owned();
    manager.create_index(by_state).await?;
    let by_contact = Index::create()
        .name("inbox_conversations_by_contact")
        .table(conversation::Entity)
        .col(C::WorkspaceId)
        .col(C::ContactId)
        .to_owned();
    manager.create_index(by_contact).await
}

async fn create_messages(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use message::Column as C;
    // Messages go along with a conversation that moves to another workspace, and it does not go before they are gone.
    let mut belongs_to = ForeignKey::create()
        .name("inbox_messages_conversation")
        .from(message::Entity, (C::WorkspaceId, C::ConversationId))
        .to(
            conversation::Entity,
            (conversation::Column::WorkspaceId, conversation::Column::Id),
        )
        .on_update(ForeignKeyAction::Cascade)
        .to_owned();
    let messages = Table::create()
        .table(message::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ConversationId))
        .col(uuid(C::ProjectId))
        .col(uuid(C::ContactId))
        .col(text(C::Direction))
        .col(text(C::Way))
        .col(timestamp_with_time_zone(C::HappenedAt))
        .col(timestamp_with_time_zone(C::TakenAt))
        .col(text_null(C::MailNumber))
        .col(blob_null(C::NumberHash))
        .col(uuid_null(C::SentId))
        .col(uuid_null(C::AnswersId))
        .col(uuid_null(C::SenderId))
        .col(uuid_null(C::GroupId))
        .col(text_null(C::VersionModule))
        .col(text_null(C::VersionKind))
        .col(uuid_null(C::VersionId))
        .col(text_null(C::Automatic))
        .col(text_null(C::Class))
        .col(boolean_null(C::Sure))
        .col(text_null(C::SortedBy))
        .col(json_binary_null(C::NotedBy))
        .col(text_null(C::Key))
        .col(blob_null(C::KeyContent))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .foreign_key(&mut belongs_to)
        .check(limit(
            "inbox_messages_direction",
            "direction IN ('ours', 'theirs') AND (direction = 'ours' OR sent_id IS NULL) AND (direction = 'theirs' OR (answers_id IS NULL AND automatic IS NULL AND class IS NULL))",
        ))
        .check(limit(
            "inbox_messages_way",
            "way IN ('delivery', 'mailbox', 'service', 'sent-folder', 'by-hand', 'form')",
        ))
        .check(limit(
            "inbox_messages_number",
            "(mail_number IS NULL OR number_hash IS NOT NULL) AND octet_length(number_hash) = 32",
        ))
        .check(limit(
            "inbox_messages_version",
            "(version_id IS NULL) = (version_module IS NULL) AND (version_id IS NULL) = (version_kind IS NULL)",
        ))
        .check(limit(
            "inbox_messages_automatic",
            "automatic IN ('away', 'received', 'delivery-report', 'mailing-list', 'other')",
        ))
        .check(limit("inbox_messages_class", CLASSES))
        .check(limit(
            "inbox_messages_sorted",
            "(class IS NULL) = (sure IS NULL) AND (class IS NULL) = (sorted_by IS NULL) AND sorted_by IN ('rule', 'model', 'person')",
        ))
        .check(limit(
            "inbox_messages_key",
            "(key IS NULL) = (key_content IS NULL) AND octet_length(key_content) = 32",
        ))
        .to_owned();
    create_workspace_table(manager, messages).await?;
    index_messages(manager).await
}

async fn index_messages(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use message::Column as C;
    let in_order = Index::create()
        .name("inbox_messages_in_order")
        .table(message::Entity)
        .col(C::WorkspaceId)
        .col(C::ConversationId)
        .col(C::HappenedAt)
        .col(C::Id)
        .to_owned();
    manager.create_index(in_order).await?;
    let one_a_number = Index::create()
        .name("inbox_messages_one_a_number")
        .table(message::Entity)
        .col(C::WorkspaceId)
        .col(C::NumberHash)
        .col(C::ConversationId)
        .and_where(Expr::col(C::NumberHash).is_not_null())
        .unique()
        .to_owned();
    manager.create_index(one_a_number).await?;
    let one_a_mail = Index::create()
        .name("inbox_messages_one_a_mail")
        .table(message::Entity)
        .col(C::WorkspaceId)
        .col(C::SentId)
        .col(C::ConversationId)
        .and_where(Expr::col(C::SentId).is_not_null())
        .unique()
        .to_owned();
    manager.create_index(one_a_mail).await?;
    let one_a_key = Index::create()
        .name("inbox_messages_one_a_key")
        .table(message::Entity)
        .col(C::WorkspaceId)
        .col(C::Key)
        .and_where(Expr::col(C::Key).is_not_null())
        .unique()
        .to_owned();
    manager.create_index(one_a_key).await?;
    let by_group = Index::create()
        .name("inbox_messages_by_group")
        .table(message::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::GroupId)
        .and_where(Expr::col(C::GroupId).is_not_null())
        .to_owned();
    manager.create_index(by_group).await?;
    let by_version = Index::create()
        .name("inbox_messages_by_version")
        .table(message::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::VersionId)
        .and_where(Expr::col(C::VersionId).is_not_null())
        .to_owned();
    manager.create_index(by_version).await?;
    // Who wants no mail any more is asked before every answer.
    let never_again = Index::create()
        .name("inbox_messages_never_again")
        .table(message::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::ContactId)
        .and_where(Expr::col(C::Class).eq("never-again"))
        .to_owned();
    manager.create_index(never_again).await
}

async fn create_texts(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use words::Column as C;
    let mut said_in = ForeignKey::create()
        .name("inbox_texts_message")
        .from(words::Entity, (C::WorkspaceId, C::MessageId))
        .to(
            message::Entity,
            (message::Column::WorkspaceId, message::Column::Id),
        )
        .on_update(ForeignKeyAction::Cascade)
        .to_owned();
    let texts = Table::create()
        .table(words::Entity)
        .col(uuid(C::MessageId))
        .col(text_null(C::Subject))
        .col(text(C::Text))
        .col(boolean(C::Shortened))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::MessageId))
        .foreign_key(&mut said_in)
        .check(limit("inbox_texts_text", "octet_length(text) <= 204800"))
        .check(limit("inbox_texts_subject", "length(subject) <= 1000"))
        .to_owned();
    create_workspace_table(manager, texts).await
}

async fn create_sortings(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use sorting::Column as C;
    let mut sorts = ForeignKey::create()
        .name("inbox_sortings_message")
        .from(sorting::Entity, (C::WorkspaceId, C::MessageId))
        .to(
            message::Entity,
            (message::Column::WorkspaceId, message::Column::Id),
        )
        .on_update(ForeignKeyAction::Cascade)
        .to_owned();
    let sortings = Table::create()
        .table(sorting::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::MessageId))
        .col(text(C::SortedBy))
        .col(text(C::Class))
        .col(boolean(C::Sure))
        .col(json_binary_null(C::ByPerson))
        .col(timestamp_with_time_zone(C::SortedAt))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .foreign_key(&mut sorts)
        .check(limit("inbox_sortings_class", CLASSES))
        .check(limit(
            "inbox_sortings_sorted_by",
            "sorted_by IN ('rule', 'model', 'person') AND (sorted_by = 'person') = (by_person IS NOT NULL)",
        ))
        .to_owned();
    create_workspace_table(manager, sortings).await?;
    let of_a_message = Index::create()
        .name("inbox_sortings_of_a_message")
        .table(sorting::Entity)
        .col(C::WorkspaceId)
        .col(C::MessageId)
        .col(C::SortedAt)
        .to_owned();
    manager.create_index(of_a_message).await
}
