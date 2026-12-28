// SPDX-License-Identifier: Apache-2.0
//! Who wrote a mail and how it came here: the address, what its server says about it, the mailbox, whether that took it for
//! spam, what hangs on it, and whether its words were left out.

use ever_pinler_db::DbErr;
use sea_orm::ConnectionTrait as _;
use sea_orm::sea_query::{
    ConditionalStatement as _, Expr, ExprTrait as _, Index, Table, TableAlterStatement,
};
use sea_orm_migration::schema::{
    boolean, json_binary_null, text_null, timestamp_with_time_zone_null, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use crate::tables::{conversation, message, text};

pub(super) struct AddWhoWrote;

impl MigrationName for AddWhoWrote {
    fn name(&self) -> &'static str {
        "m0005_who_wrote"
    }
}

/// The builder writes no rule for a table that is there already.
const RULES: [&str; 3] = [
    "ALTER TABLE inbox_messages ADD CONSTRAINT inbox_messages_sender_proof CHECK (sender_proof IN ('proven', 'forged', 'not-said'))",
    "ALTER TABLE inbox_messages ADD CONSTRAINT inbox_messages_written_from CHECK (length(written_from) BETWEEN 3 AND 320)",
    "ALTER TABLE inbox_messages ADD CONSTRAINT inbox_messages_came CHECK (direction = 'theirs' OR (writer_id IS NULL AND written_from IS NULL AND sender_proof IS NULL AND mailbox_id IS NULL AND NOT was_spam AND NOT left_out))",
];

#[async_trait::async_trait]
impl MigrationTrait for AddWhoWrote {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.alter_table(of_messages()).await?;
        let texts = Table::alter()
            .table(text::Entity)
            .add_column(json_binary_null(text::Column::Attachments))
            .to_owned();
        manager.alter_table(texts).await?;
        let conversations = Table::alter()
            .table(conversation::Entity)
            .add_column(timestamp_with_time_zone_null(
                conversation::Column::FloodedAt,
            ))
            .to_owned();
        manager.alter_table(conversations).await?;
        for rule in RULES {
            manager.get_connection().execute_unprepared(rule).await?;
        }
        index_messages(manager).await
    }
}

/// The mailbox is named without a reference: a message goes along with its conversation to another workspace, and one row
/// cannot follow two others.
fn of_messages() -> TableAlterStatement {
    use message::Column as C;
    Table::alter()
        .table(message::Entity)
        .add_column(uuid_null(C::MailboxId))
        .add_column(boolean(C::WasSpam).default(false))
        .add_column(uuid_null(C::WriterId))
        .add_column(text_null(C::WrittenFrom))
        .add_column(text_null(C::SenderProof))
        .add_column(boolean(C::LeftOut).default(false))
        .to_owned()
}

async fn index_messages(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use message::Column as C;
    let index = |name: &str, columns: Vec<C>, only: Expr| {
        let mut index = Index::create().name(name).table(message::Entity).to_owned();
        for column in columns {
            index.col(column);
        }
        index.and_where(only).to_owned()
    };
    // An erase asks who wrote in the conversation of somebody else, and so does whoever looks for a "never again".
    let by_writer = index(
        "inbox_messages_by_writer",
        vec![C::WorkspaceId, C::WriterId, C::HappenedAt],
        Expr::col(C::WriterId).is_not_null(),
    );
    manager.create_index(by_writer).await?;
    // Before each mail it is counted how many kept their words lately.
    let of_a_conversation = index(
        "inbox_messages_kept_here",
        vec![C::WorkspaceId, C::ConversationId, C::TakenAt],
        Expr::col(C::Direction)
            .eq("theirs")
            .and(Expr::col(C::LeftOut).not()),
    );
    manager.create_index(of_a_conversation).await?;
    let from_an_address = index(
        "inbox_messages_kept_from",
        vec![C::WorkspaceId, C::ProjectId, C::WrittenFrom, C::TakenAt],
        Expr::col(C::WrittenFrom)
            .is_not_null()
            .and(Expr::col(C::LeftOut).not()),
    );
    manager.create_index(from_an_address).await
}
