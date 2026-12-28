// SPDX-License-Identifier: Apache-2.0
//! What happens to the data of this module when a workspace is exported, erased or moved. No table holds a sealed value,
//! so every table goes out as it is, page by page.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{Txn, erase_rows, move_rows, page_by};
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};

use crate::tables::{LINK_COUNTS, LINKS, TEXTS, VERSION_PICTURES, declared};

pub(crate) struct TemplatesPlan;

/// The columns that put the rows of a workspace into one order: the rest of the key.
fn order_of(table: &TableName) -> &'static [&'static str] {
    if *table == TEXTS {
        return &["item_id", "language"];
    }
    if *table == VERSION_PICTURES {
        return &["version_id", "picture_id"];
    }
    if *table == LINKS {
        return &["project_id", "address_key"];
    }
    if *table == LINK_COUNTS {
        return &["project_id", "host"];
    }
    &["id"]
}

#[async_trait]
impl DataPlan for TemplatesPlan {
    fn tables(&self) -> Vec<TableName> {
        declared().into_iter().map(|table| table.name).collect()
    }

    fn personal(&self) -> Personal {
        // Links are counted without a name, and an approval for one person holds a mark that leads back to nobody.
        Personal::NotAsked(
            "A text may name this person. Look through the texts and their versions.",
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
                let rows = page_by(txn, &table, workspace, order_of(&table), page).await?;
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
        // The other way round than they are made: a yes keeps its version.
        for table in self.tables().into_iter().rev() {
            erase_rows(txn, &table, workspace).await?;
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
            // Both may have an hour of all their projects, and only one can stay. The other one is over soon.
            if table == LINK_COUNTS {
                erase_rows(txn, &table, from).await?;
            } else {
                move_rows(txn, &table, from, to).await?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
