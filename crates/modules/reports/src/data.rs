// SPDX-License-Identifier: Apache-2.0
//! What happens to the saved views and the agency reports of a workspace when it is exported, erased or moved.
//!
//! An approval belongs to the client that gave it and to the agency that reads it. The client takes it along in an
//! export. It goes when either of them is erased, and moves with either of them.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{Txn, erase_rows, move_rows, page_of};
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};
use sea_orm::sea_query::Expr;
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _};

use crate::agency::tables::approval::{Column as Approval, Entity as Approvals};
use crate::agency::tables::{APPROVALS, CHOSEN, LINKS, REPORTS};
use crate::tables::SAVED_VIEWS;

pub(crate) struct ReportsPlan;

/// The tables of the module, each with the column an export reads it in the order of.
const TABLES: [(TableName, &str); 5] = [
    (SAVED_VIEWS, "id"),
    (REPORTS, "id"),
    (LINKS, "digest"),
    (APPROVALS, "id"),
    (CHOSEN, "approval_id"),
];

#[async_trait]
impl DataPlan for ReportsPlan {
    fn tables(&self) -> Vec<TableName> {
        TABLES.into_iter().map(|(table, _)| table).collect()
    }

    fn personal(&self) -> Personal {
        Personal::Nothing(
            "It keeps saved views, reports for clients and which client let their numbers into one.",
        )
    }

    async fn export(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        for (table, order) in TABLES {
            for page in 0.. {
                let rows = page_of(txn, &table, workspace, order, page).await?;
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

    async fn erase(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
    ) -> Result<(), PlanError> {
        for (table, _) in TABLES {
            erase_rows(txn, &table, workspace).await?;
        }
        let received = Approval::ReportWorkspaceId.eq(workspace.uuid());
        let erased = Approvals::delete_many().filter(received).exec(txn.conn());
        erased.await?;
        Ok(())
    }

    async fn relocate(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<(), PlanError> {
        for (table, _) in TABLES {
            move_rows(txn, &table, from, to).await?;
        }
        Approvals::update_many()
            .col_expr(Approval::ReportWorkspaceId, Expr::value(to.uuid()))
            .filter(Approval::ReportWorkspaceId.eq(from.uuid()))
            .exec(txn.conn())
            .await?;
        Ok(())
    }
}
