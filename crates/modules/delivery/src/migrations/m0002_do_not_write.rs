// SPDX-License-Identifier: Apache-2.0
//! The list "do not write", with the keys and the marks it finds somebody by.

use ever_pinler_db::{DbErr, create_workspace_table};
use sea_orm::sea_query::{
    ColumnType, ConditionalStatement as _, Expr, ExprTrait as _, ForeignKey, ForeignKeyAction,
    Index, Table,
};
use sea_orm_migration::schema::{
    array, big_integer, blob, boolean, json_binary, json_binary_null, text, text_null,
    timestamp_with_time_zone, timestamp_with_time_zone_null, uuid, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager, async_trait};

use super::limit;
use crate::blocks::marks;
use crate::tables::{block, block_mark, clients, import_piece};

pub(super) struct CreateDoNotWrite;

impl MigrationName for CreateDoNotWrite {
    fn name(&self) -> &'static str {
        "m0002_do_not_write"
    }
}

#[async_trait::async_trait]
impl MigrationTrait for CreateDoNotWrite {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        create_clients(manager).await?;
        marks::create_table(manager).await?;
        create_blocks(manager).await?;
        index_blocks(manager).await?;
        create_marks(manager).await?;
        create_pieces(manager).await
    }
}

async fn create_clients(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use clients::Column as C;
    let clients = Table::create()
        .table(clients::Entity)
        .col(boolean(C::Separate))
        .col(json_binary(C::ChangedBy))
        .col(timestamp_with_time_zone(C::ChangedAt))
        .primary_key(Index::create().col(C::WorkspaceId))
        .to_owned();
    create_workspace_table(manager, clients).await
}

async fn create_blocks(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use block::Column as C;
    let blocks = Table::create()
        .table(block::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(text(C::Level))
        .col(uuid_null(C::AudienceId))
        .col(text(C::Reason))
        .col(boolean(C::OnlyHere))
        .col(boolean(C::Company))
        .col(blob(C::Mark))
        .col(text_null(C::Shown))
        .col(array(C::Others, ColumnType::Text))
        .col(uuid_null(C::ContactId))
        .col(timestamp_with_time_zone_null(C::HappenedAt))
        .col(timestamp_with_time_zone(C::LastSaidAt))
        .col(text_null(C::Because))
        .col(text_null(C::Piece))
        .col(text_null(C::Origin))
        .col(text_null(C::Note))
        .col(json_binary(C::NotedBy))
        .col(timestamp_with_time_zone(C::NotedAt))
        .col(timestamp_with_time_zone_null(C::LiftedAt))
        .col(text_null(C::LiftedAs))
        .col(json_binary_null(C::LiftedBy))
        .col(text_null(C::LiftedWhy))
        .col(uuid_null(C::ConsentId))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .check(limit(
            "delivery_blocks_level",
            "level IN ('workspace', 'project', 'audience') \
             AND (level = 'audience') = (audience_id IS NOT NULL)",
        ))
        .check(limit(
            "delivery_blocks_reason",
            "CASE level \
             WHEN 'workspace' THEN reason IN \
             ('unsubscribe-all', 'complaint', 'hard-bounce', 'erased', 'legal', 'manual') \
             WHEN 'project' THEN reason IN ('manual', 'not-this-product') \
             ELSE reason = 'not-this-audience' END",
        ))
        .check(limit(
            "delivery_blocks_company",
            "NOT company OR reason = 'manual'",
        ))
        .check(limit(
            "delivery_blocks_only_here",
            "NOT only_here OR reason IN ('unsubscribe-all', 'complaint')",
        ))
        .check(limit("delivery_blocks_mark", "octet_length(mark) = 32"))
        .check(limit(
            "delivery_blocks_erased",
            "reason <> 'erased' OR (shown IS NULL AND others = '{}' AND note IS NULL)",
        ))
        .check(limit(
            "delivery_blocks_words",
            "length(note) <= 500 AND length(origin) <= 500",
        ))
        .check(limit("delivery_blocks_why", "length(lifted_why) <= 500"))
        .check(limit(
            "delivery_blocks_lifted",
            "(lifted_at IS NULL) = (lifted_as IS NULL) \
             AND (lifted_by IS NOT NULL) = coalesce(lifted_as IN ('owner', 'sorted-wrongly'), false) \
             AND (consent_id IS NOT NULL) = coalesce(lifted_as = 'signed-up-again', false) \
             AND (lifted_why IS NULL OR coalesce(lifted_as = 'owner', false))",
        ))
        .to_owned();
    create_workspace_table(manager, blocks).await
}

async fn index_blocks(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use block::Column as C;
    // Two causes without a record, or without a piece, are the same one, so an empty place counts as equal.
    let one_a_cause = Index::create()
        .name("delivery_blocks_one_a_cause")
        .table(block::Entity)
        .col(C::WorkspaceId)
        .col(C::Mark)
        .col(C::Reason)
        .col(C::Level)
        .col(C::ProjectId)
        .col(C::AudienceId)
        .col(C::Because)
        .col(C::Piece)
        .unique()
        .nulls_not_distinct()
        .and_where(Expr::col(C::LiftedAt).is_null())
        .to_owned();
    manager.create_index(one_a_cause).await?;
    let by_record = Index::create()
        .name("delivery_blocks_by_record")
        .table(block::Entity)
        .col(C::WorkspaceId)
        .col(C::Because)
        .and_where(Expr::col(C::Because).is_not_null())
        .to_owned();
    manager.create_index(by_record).await?;
    // The page of the list shows the newest entries of a project first.
    let newest = Index::create()
        .name("delivery_blocks_newest")
        .table(block::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::NotedAt)
        .col(C::Id)
        .to_owned();
    manager.create_index(newest).await
}

async fn create_marks(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use block_mark::Column as C;
    let mut of_an_entry = ForeignKey::create()
        .name("delivery_block_marks_block")
        .from(block_mark::Entity, (C::WorkspaceId, C::BlockId))
        .to(
            block::Entity,
            (block::Column::WorkspaceId, block::Column::Id),
        )
        .on_update(ForeignKeyAction::Cascade)
        .on_delete(ForeignKeyAction::Cascade)
        .to_owned();
    let marks = Table::create()
        .table(block_mark::Entity)
        .col(blob(C::Mark))
        .col(uuid(C::BlockId))
        .primary_key(
            Index::create()
                .col(C::WorkspaceId)
                .col(C::Mark)
                .col(C::BlockId),
        )
        .foreign_key(&mut of_an_entry)
        .check(limit(
            "delivery_block_marks_mark",
            "octet_length(mark) = 32",
        ))
        .to_owned();
    create_workspace_table(manager, marks).await?;
    let by_entry = Index::create()
        .name("delivery_block_marks_by_entry")
        .table(block_mark::Entity)
        .col(C::WorkspaceId)
        .col(C::BlockId)
        .to_owned();
    manager.create_index(by_entry).await
}

async fn create_pieces(manager: &SchemaManager<'_>) -> Result<(), DbErr> {
    use import_piece::Column as C;
    let pieces = Table::create()
        .table(import_piece::Entity)
        .col(uuid(C::Id))
        .col(uuid(C::ProjectId))
        .col(text(C::Key))
        .col(blob(C::Lines))
        .col(big_integer(C::New))
        .col(big_integer(C::Stopped))
        .col(timestamp_with_time_zone(C::TakenAt))
        .primary_key(Index::create().col(C::WorkspaceId).col(C::Id))
        .check(limit(
            "delivery_import_pieces_key",
            "length(key) BETWEEN 1 AND 200",
        ))
        .check(limit(
            "delivery_import_pieces_lines",
            "octet_length(lines) = 32",
        ))
        .to_owned();
    create_workspace_table(manager, pieces).await?;
    let one_a_key = Index::create()
        .name("delivery_import_pieces_one_a_key")
        .table(import_piece::Entity)
        .col(C::WorkspaceId)
        .col(C::ProjectId)
        .col(C::Key)
        .unique()
        .to_owned();
    manager.create_index(one_a_key).await
}
