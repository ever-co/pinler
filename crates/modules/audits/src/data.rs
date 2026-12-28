// SPDX-License-Identifier: Apache-2.0
//! What happens to the crawls when a workspace is exported, erased or moved.

use std::pin::pin;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};
use futures_util::StreamExt;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use serde::Serialize;

use crate::crawls::HOLDING;
use crate::tables::crawl::State;
use crate::tables::{CRAWLS, IDEAS, ISSUES, LINKS, PAGES, crawl, idea, issue, link, page};

pub(crate) struct CrawlsPlan;

/// Why a crawl ended when its workspace moved.
const MOVED_INTO_BUSY: &str =
    "The crawl ended when its workspace moved into one that had a crawl of its own.";

/// Hands every row of a table of the workspace to the sink as the database sends it, so the rows of a large table are
/// never all in memory.
async fn export_rows<E>(
    txn: &Txn,
    table: &TableName,
    workspace: WorkspaceId,
    column: E::Column,
    sink: &mut dyn ExportSink,
) -> Result<(), PlanError>
where
    E: EntityTrait,
    E::Model: Serialize + Send,
{
    let rows = E::find()
        .filter(column.eq(workspace.uuid()))
        .stream(txn.conn())
        .await?;
    let mut rows = pin!(rows);
    while let Some(row) = rows.next().await {
        sink.row(table, serde_json::to_value(row?)?).await?;
    }
    Ok(())
}

async fn erase_rows<E: EntityTrait>(
    txn: &Txn,
    workspace: WorkspaceId,
    column: E::Column,
) -> Result<(), DbErr> {
    E::delete_many()
        .filter(column.eq(workspace.uuid()))
        .exec(txn.conn())
        .await?;
    Ok(())
}

async fn move_rows<E: EntityTrait>(
    txn: &Txn,
    from: WorkspaceId,
    to: WorkspaceId,
    column: E::Column,
) -> Result<(), DbErr> {
    E::update_many()
        .col_expr(column, Expr::value(to.uuid()))
        .filter(column.eq(from.uuid()))
        .exec(txn.conn())
        .await?;
    Ok(())
}

#[async_trait]
impl DataPlan for CrawlsPlan {
    fn tables(&self) -> Vec<TableName> {
        vec![CRAWLS, PAGES, LINKS, ISSUES, IDEAS]
    }

    fn personal(&self) -> Personal {
        Personal::Nothing("It keeps what a crawl read from the project's own site.")
    }

    async fn export(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        export_rows::<crawl::Entity>(txn, &CRAWLS, workspace, crawl::Column::WorkspaceId, sink)
            .await?;
        export_rows::<page::Entity>(txn, &PAGES, workspace, page::Column::WorkspaceId, sink)
            .await?;
        export_rows::<link::Entity>(txn, &LINKS, workspace, link::Column::WorkspaceId, sink)
            .await?;
        export_rows::<issue::Entity>(txn, &ISSUES, workspace, issue::Column::WorkspaceId, sink)
            .await?;
        export_rows::<idea::Entity>(txn, &IDEAS, workspace, idea::Column::WorkspaceId, sink).await
    }

    async fn erase(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
    ) -> Result<(), PlanError> {
        erase_rows::<idea::Entity>(txn, workspace, idea::Column::WorkspaceId).await?;
        erase_rows::<issue::Entity>(txn, workspace, issue::Column::WorkspaceId).await?;
        erase_rows::<link::Entity>(txn, workspace, link::Column::WorkspaceId).await?;
        erase_rows::<page::Entity>(txn, workspace, page::Column::WorkspaceId).await?;
        Ok(erase_rows::<crawl::Entity>(txn, workspace, crawl::Column::WorkspaceId).await?)
    }

    /// A crawl that was not over moves as paused: its round was queued for the old workspace, and a person goes on
    /// with it in the new one. When the new workspace has such a crawl already, the one that moves ends, as a
    /// workspace holds one at a time.
    async fn relocate(
        &self,
        cx: &ModuleContext,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<(), PlanError> {
        let held = crawl::Entity::find()
            .filter(crawl::Column::WorkspaceId.eq(to.uuid()))
            .filter(crawl::Column::State.is_in(HOLDING))
            .count(txn.conn())
            .await?;
        let moving = crawl::Entity::update_many()
            .filter(crawl::Column::WorkspaceId.eq(from.uuid()))
            .filter(crawl::Column::State.is_in(HOLDING));
        let moving = if held > 0 {
            moving
                .col_expr(crawl::Column::State, Expr::value(State::Failed))
                .col_expr(crawl::Column::Message, Expr::value(Some(MOVED_INTO_BUSY)))
                .col_expr(crawl::Column::EndedAt, Expr::value(Some(cx.now())))
        } else {
            moving.col_expr(crawl::Column::State, Expr::value(State::Paused))
        };
        moving.exec(txn.conn()).await?;
        move_rows::<crawl::Entity>(txn, from, to, crawl::Column::WorkspaceId).await?;
        move_rows::<page::Entity>(txn, from, to, page::Column::WorkspaceId).await?;
        move_rows::<link::Entity>(txn, from, to, link::Column::WorkspaceId).await?;
        move_rows::<idea::Entity>(txn, from, to, idea::Column::WorkspaceId).await?;
        Ok(move_rows::<issue::Entity>(txn, from, to, issue::Column::WorkspaceId).await?)
    }
}
