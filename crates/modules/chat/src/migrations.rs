// SPDX-License-Identifier: Apache-2.0
//! The migrations of this module, the oldest first.

use ever_pinler_db::{DbErr, create_workspace_table};
use sea_orm::sea_query::{Check, Expr, ForeignKey, ForeignKeyAction, Index, Table};
use sea_orm_migration::schema::{
    big_integer_null, integer, integer_null, json_binary, json_binary_null, pk_uuid, text,
    text_null, timestamp_with_time_zone, timestamp_with_time_zone_null, uuid, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use crate::tables::{conversation, message, panel};

pub(crate) fn all() -> Vec<Box<dyn MigrationTrait>> {
    vec![Box::new(CreateConversations), Box::new(CreatePanels)]
}

struct CreateConversations;

impl MigrationName for CreateConversations {
    fn name(&self) -> &'static str {
        "m0001_conversations"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateConversations {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_conversations(manager).await?;
        create_messages(manager).await
    }
}

async fn create_conversations(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let conversations = Table::create()
        .table(conversation::Entity)
        .col(pk_uuid(conversation::Column::Id))
        .col(text(conversation::Column::Owner))
        .col(text(conversation::Column::Title))
        .col(uuid_null(conversation::Column::ProjectId))
        .col(timestamp_with_time_zone(conversation::Column::CreatedAt))
        .col(timestamp_with_time_zone(conversation::Column::UpdatedAt))
        .col(timestamp_with_time_zone_null(
            conversation::Column::WritingUntil,
        ))
        .col(timestamp_with_time_zone_null(
            conversation::Column::StopAskedAt,
        ))
        .check(limit(
            "chat_conversations_title",
            "char_length(title) BETWEEN 1 AND 120",
        ))
        .check(limit(
            "chat_conversations_owner",
            "char_length(owner) BETWEEN 1 AND 200",
        ))
        .to_owned();
    create_workspace_table(manager, conversations).await?;
    let of_owner = Index::create()
        .name("chat_conversations_of_owner")
        .table(conversation::Entity)
        .col(conversation::Column::WorkspaceId)
        .col(conversation::Column::Owner)
        .col(conversation::Column::UpdatedAt)
        .to_owned();
    manager.create_index(of_owner).await
}

async fn create_messages(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    let mut of_conversation = ForeignKey::create()
        .name("chat_messages_conversation")
        .from(message::Entity, message::Column::ConversationId)
        .to(conversation::Entity, conversation::Column::Id)
        .on_delete(ForeignKeyAction::Cascade)
        .to_owned();
    let messages = Table::create()
        .table(message::Entity)
        .col(pk_uuid(message::Column::Id))
        .col(uuid(message::Column::ConversationId))
        .col(integer(message::Column::Position))
        .col(text(message::Column::Author))
        .col(text(message::Column::Text))
        .col(json_binary(message::Column::Parts))
        .col(json_binary_null(message::Column::Context))
        .col(text(message::Column::State))
        .col(text_null(message::Column::Failure))
        .col(big_integer_null(message::Column::InputTokens))
        .col(big_integer_null(message::Column::OutputTokens))
        .col(timestamp_with_time_zone(message::Column::CreatedAt))
        .foreign_key(&mut of_conversation)
        .check(limit("chat_messages_position", "position >= 0"))
        .check(limit(
            "chat_messages_author",
            "author IN ('person', 'assistant')",
        ))
        .check(limit(
            "chat_messages_state",
            "state IN ('done', 'writing', 'waiting', 'stopped', 'failed')",
        ))
        .check(limit(
            "chat_messages_parts",
            "jsonb_typeof(parts) = 'array'",
        ))
        .to_owned();
    create_workspace_table(manager, messages).await?;
    let in_order = Index::create()
        .unique()
        .name("chat_messages_in_order")
        .table(message::Entity)
        .col(message::Column::ConversationId)
        .col(message::Column::Position)
        .to_owned();
    manager.create_index(in_order).await?;
    let by_workspace = Index::create()
        .name("chat_messages_by_workspace")
        .table(message::Entity)
        .col(message::Column::WorkspaceId)
        .to_owned();
    manager.create_index(by_workspace).await
}

struct CreatePanels;

impl MigrationName for CreatePanels {
    fn name(&self) -> &'static str {
        "m0002_panels"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreatePanels {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let panels = Table::create()
            .table(panel::Entity)
            .col(pk_uuid(panel::Column::Id))
            .col(text(panel::Column::Owner))
            .col(text_null(panel::Column::Place))
            .col(integer_null(panel::Column::Width))
            .col(timestamp_with_time_zone(panel::Column::UpdatedAt))
            .check(limit(
                "chat_panels_owner",
                "char_length(owner) BETWEEN 1 AND 200",
            ))
            .check(limit(
                "chat_panels_place",
                "place IN ('closed', 'left', 'right', 'full')",
            ))
            .check(limit("chat_panels_width", "width BETWEEN 320 AND 640"))
            .to_owned();
        create_workspace_table(manager, panels).await?;
        let of_owner = Index::create()
            .name("chat_panels_of_owner")
            .table(panel::Entity)
            .col(panel::Column::WorkspaceId)
            .col(panel::Column::Owner)
            .col(panel::Column::UpdatedAt)
            .to_owned();
        manager.create_index(of_owner).await
    }
}

/// A rule of the database, in its own words.
fn limit(name: &'static str, rule: &'static str) -> Check {
    Check::named(name, Expr::cust(rule))
}
