// SPDX-License-Identifier: Apache-2.0
//! What happens to the conversations of a workspace when it is exported, erased or moved. No table holds a sealed
//! value, so every table goes out as it is, page by page.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{TableDecl, Txn, erase_rows, move_rows, page_of};
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};

use crate::tables::declared;

pub(crate) struct ChatPlan;

#[async_trait]
impl DataPlan for ChatPlan {
    /// Every table with rows of workspaces, in the order they are made.
    fn tables(&self) -> Vec<TableName> {
        let tables = declared().into_iter().filter(TableDecl::holds_workspaces);
        tables.map(|table| table.name).collect()
    }

    fn personal(&self) -> Personal {
        Personal::NotAsked(
            "A conversation in the chat may name this person. Whoever used the chat can look through their own \
             conversations and delete those.",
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
        for table in self.tables() {
            move_rows(txn, &table, from, to).await?;
        }
        Ok(())
    }
}
