// SPDX-License-Identifier: Apache-2.0
//! What happens to the data of this module when a workspace is exported, erased or moved. No table holds a sealed value,
//! so every table goes out as it is, page by page.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_core::principal::Workspace;
use ever_pinler_db::{TableDecl, Txn, erase_rows, move_rows, page_of};
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};

use crate::tables::declared;

pub(crate) struct SubmissionsPlan;

/// Every table with rows of workspaces, in the order they are made.
fn planned() -> impl Iterator<Item = TableDecl> {
    declared().into_iter().filter(TableDecl::holds_workspaces)
}

/// The column a table is read in the order of: its key. A table without an id has one row a project.
fn key_of(table: &TableDecl) -> &'static str {
    let id = format!("{}.id", table.name);
    if table.column_names().contains(&id) {
        "id"
    } else {
        "project_id"
    }
}

#[async_trait]
impl DataPlan for SubmissionsPlan {
    fn tables(&self) -> Vec<TableName> {
        planned().map(|table| table.name).collect()
    }

    fn personal(&self) -> Personal {
        Personal::NotAsked(
            "A press release may name this person as its contact or quote them. Look through the press releases \
             of the project.",
        )
    }

    async fn export(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        for table in planned() {
            let (name, key) = (&table.name, key_of(&table));
            for page in 0.. {
                let rows = page_of(txn, name, workspace, key, page).await?;
                if rows.is_empty() {
                    break;
                }
                for row in rows {
                    sink.row(name, row).await?;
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
        for table in self.tables() {
            move_rows(txn, &table, from, to).await?;
        }
        Ok(())
    }

    async fn demo(
        &self,
        cx: &ModuleContext,
        txn: &Txn,
        workspace: &Workspace,
    ) -> Result<(), PlanError> {
        crate::demo::fill(cx, txn, workspace).await
    }
}
