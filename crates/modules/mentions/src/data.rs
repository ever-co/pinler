// SPDX-License-Identifier: Apache-2.0
//! What happens to the data of this module when a workspace is exported, erased or moved. No table holds a sealed value,
//! so every table goes out as it is, page by page.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{Txn, erase_rows, move_rows, page_of};
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};

use crate::tables::declared;

pub(crate) struct MentionsPlan;

/// The column a table is read in the order of: its key.
fn key_of(table: &TableName) -> &'static str {
    match table.as_str() {
        "mentions_question_sets" | "mentions_settings" => "project_id",
        _ => "id",
    }
}

#[async_trait]
impl DataPlan for MentionsPlan {
    fn tables(&self) -> Vec<TableName> {
        declared().into_iter().map(|table| table.name).collect()
    }

    fn personal(&self) -> Personal {
        Personal::NotAsked(
            "Outreach keeps who a pitch went to and what they answered. Look for this person there and delete \
             their replies.",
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
