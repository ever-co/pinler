// SPDX-License-Identifier: Apache-2.0
//! What happens to the tables of the host when a workspace is exported, erased or moved.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use sea_orm::sea_query::{Alias, Expr, ExprTrait, Func, Order, Query};
use sea_orm::{ConnectionTrait, DbErr, JsonValue};

use crate::connection::Txn;
use crate::tables::WORKSPACE_COLUMN;

/// The data plan of one part of the host, for its own tables. Modules have a plan of their own.
///
/// It works in a transaction of the role that owns the tables, which sees every workspace: every query filters by the
/// workspace it was given.
#[async_trait]
pub trait HostPlan: Send + Sync {
    /// The tables it covers: every table of this part of the host with data of workspaces.
    fn tables(&self) -> Vec<TableName>;

    /// One page of the rows of a table that a workspace takes along in an export. Pages count from zero, and the one after
    /// the last is empty. Sealed values are left out, and so is a table that only keeps the host running.
    async fn export(
        &self,
        txn: &Txn,
        table: &TableName,
        workspace: WorkspaceId,
        page: u64,
    ) -> Result<Vec<JsonValue>, DbErr>;

    /// Erases every row of a workspace.
    async fn erase(&self, txn: &Txn, workspace: WorkspaceId) -> Result<(), DbErr> {
        for table in self.tables() {
            erase_rows(txn, &table, workspace).await?;
        }
        Ok(())
    }

    /// Gives every row of one workspace to another.
    async fn relocate(&self, txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), DbErr> {
        for table in self.tables() {
            move_rows(txn, &table, from, to).await?;
        }
        Ok(())
    }
}

/// How many rows are in one page of an export.
const PAGE: u64 = 500;

/// One page of the rows of a workspace as JSON, in the order of a column.
pub async fn page_of(
    txn: &Txn,
    table: &TableName,
    workspace: WorkspaceId,
    order: &'static str,
    page: u64,
) -> Result<Vec<JsonValue>, DbErr> {
    page_by(txn, table, workspace, &[order], page).await
}

/// The same for a table whose key has several columns besides the workspace. No two rows may be equal in all of `order`:
/// the pages of an export are asked for one by one, and rows without an order between them could be missed.
pub async fn page_by(
    txn: &Txn,
    table: &TableName,
    workspace: WorkspaceId,
    order: &[&'static str],
    page: u64,
) -> Result<Vec<JsonValue>, DbErr> {
    let mut rows = Query::select()
        .expr_as(Func::cust("to_jsonb").arg(Expr::col("one")), "one")
        .from_as(Alias::new(table.as_str()), "one")
        .and_where(of(workspace))
        .limit(PAGE)
        .offset(page * PAGE)
        .to_owned();
    for column in order {
        rows.order_by(*column, Order::Asc);
    }
    let rows = txn.conn().query_all(&rows).await?;
    rows.iter().map(|row| row.try_get("", "one")).collect()
}

/// Erases the rows of a workspace from a table.
pub async fn erase_rows(txn: &Txn, table: &TableName, workspace: WorkspaceId) -> Result<(), DbErr> {
    let erase = Query::delete()
        .from_table(Alias::new(table.as_str()))
        .and_where(of(workspace))
        .to_owned();
    txn.conn().execute(&erase).await.map(drop)
}

/// Gives the rows of a table from one workspace to another.
pub async fn move_rows(
    txn: &Txn,
    table: &TableName,
    from: WorkspaceId,
    to: WorkspaceId,
) -> Result<(), DbErr> {
    let give = Query::update()
        .table(Alias::new(table.as_str()))
        .value(WORKSPACE_COLUMN, to.uuid())
        .and_where(of(from))
        .to_owned();
    txn.conn().execute(&give).await.map(drop)
}

fn of(workspace: WorkspaceId) -> Expr {
    Expr::col(WORKSPACE_COLUMN).eq(workspace.uuid())
}
