// SPDX-License-Identifier: Apache-2.0
//! What happens to the data of this module when a workspace is exported, erased or moved. No table holds a sealed value,
//! so every table goes out as it is, page by page.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, TableDecl, Txn, erase_rows, move_rows, page_of};
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};
use sea_orm::entity::prelude::*;

use crate::social::tables::budget;
use crate::tables::declared;

const BUDGET: TableName = TableName::from_static("site_data_social_budgets");

pub(crate) struct SiteDataPlan;

#[async_trait]
impl DataPlan for SiteDataPlan {
    /// Every table with rows of workspaces, in the order they are made.
    fn tables(&self) -> Vec<TableName> {
        let tables = declared().into_iter().filter(TableDecl::holds_workspaces);
        tables.map(|table| table.name).collect()
    }

    fn personal(&self) -> Personal {
        Personal::NotAsked(
            "A public profile or post may name this person. Check the project's social accounts and posts.",
        )
    }

    async fn export(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        for table in self.tables() {
            for page in 0.. {
                let rows = page_of(txn, &table, workspace, "id", page).await?;
                if rows.is_empty() {
                    break;
                }
                for row in rows {
                    sink.row(&table, row).await?;
                }
            }
        }
        Ok(())
    }

    /// A table goes before the tables it refers to.
    async fn erase(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
    ) -> Result<(), PlanError> {
        for table in self.tables().iter().rev() {
            erase_rows(txn, table, workspace).await?;
        }
        Ok(())
    }

    async fn relocate(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<(), PlanError> {
        if from == to {
            return Ok(());
        }
        for table in self.tables() {
            if table == BUDGET {
                move_budget(txn, from, to).await?;
            } else {
                move_rows(txn, &table, from, to).await?;
            }
        }
        Ok(())
    }
}

/// Carry over spend and stops for the latest UTC day without increasing the destination's allowance.
async fn move_budget(txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), DbErr> {
    use budget::Column as C;
    let rows = budget::Entity::update_many()
        .col_expr(C::UpdatedAt, Expr::col(C::UpdatedAt))
        .filter(C::WorkspaceId.is_in([from.uuid(), to.uuid()]))
        .exec_with_returning(txn.conn())
        .await?;
    let Some(source) = rows.iter().find(|row| row.workspace_id == from.uuid()) else {
        return Ok(());
    };
    let Some(target) = rows.iter().find(|row| row.workspace_id == to.uuid()) else {
        return budget::Entity::update_many()
            .filter(C::WorkspaceId.eq(from.uuid()))
            .col_expr(C::WorkspaceId, Expr::val(to.uuid()))
            .col_expr(C::DailyCents, Expr::val(0_i64))
            .exec(txn.conn())
            .await
            .map(drop);
    };
    let day = source.day.max(target.day);
    let mut total = 0_i64;
    let mut halted = false;
    for row in rows.iter().filter(|row| row.day == day) {
        total = total.saturating_add(row.spent_micros);
        halted |= row.halted;
    }
    budget::Entity::update_many()
        .filter(C::WorkspaceId.eq(to.uuid()))
        .col_expr(C::Day, Expr::val(day))
        .col_expr(C::SpentMicros, Expr::val(total))
        .col_expr(C::Halted, Expr::val(halted))
        .col_expr(
            C::UpdatedAt,
            Expr::val(source.updated_at.max(target.updated_at)),
        )
        .exec(txn.conn())
        .await?;
    erase_rows(txn, &BUDGET, from).await
}

#[cfg(test)]
mod tests;
