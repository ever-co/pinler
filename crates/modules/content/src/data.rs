// SPDX-License-Identifier: Apache-2.0
//! What happens to the data of this module when a workspace is exported, erased or moved. A table goes out page by page.
//! The sealed secrets of the webhooks stay out of an export, and are sealed again for the workspace they move to.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{TableDecl, Txn, erase_rows, move_rows, page_of};
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};

use crate::tables::declared;
use crate::webhooks::reseal;

pub(crate) struct ContentPlanOfData;

/// The column no export holds.
const SEALED: &str = "sealed_secret";

/// The column a table is read in the order of: its key.
fn key_of(table: &TableName) -> &'static str {
    if matches!(table.as_str(), "content_settings" | "content_sites") {
        return "project_id";
    }
    "id"
}

#[async_trait]
impl DataPlan for ContentPlanOfData {
    /// Every table, in the order they are made.
    fn tables(&self) -> Vec<TableName> {
        let tables = declared().into_iter().filter(TableDecl::holds_workspaces);
        tables.map(|table| table.name).collect()
    }

    fn personal(&self) -> Personal {
        Personal::NotAsked(
            "An article may name this person. Look through the articles and their drafts.",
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
                let rows = page_of(txn, &table, workspace, key_of(&table), page).await?;
                if rows.is_empty() {
                    break;
                }
                for mut row in rows {
                    if let Some(row) = row.as_object_mut() {
                        row.remove(SEALED);
                    }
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
        cx: &ModuleContext,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<(), PlanError> {
        reseal(cx.vault(), txn, from, to).await?;
        for table in self.tables() {
            move_rows(txn, &table, from, to).await?;
        }
        Ok(())
    }
}
