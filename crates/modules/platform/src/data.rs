// SPDX-License-Identifier: Apache-2.0
//! What happens to the checks when a workspace is exported, erased or moved.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::Txn;
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};

use crate::checks;

pub(crate) struct ChecksPlan;

#[async_trait]
impl DataPlan for ChecksPlan {
    fn tables(&self) -> Vec<TableName> {
        vec![checks::TABLE]
    }

    fn personal(&self) -> Personal {
        Personal::Nothing("It keeps how the checks of the installation went.")
    }

    async fn export(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        for check in checks::all_of(txn, workspace).await? {
            let row = serde_json::to_value(check)?;
            sink.row(&checks::TABLE, row).await?;
        }
        Ok(())
    }

    async fn erase(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
    ) -> Result<(), PlanError> {
        Ok(checks::erase(txn, workspace).await?)
    }

    async fn relocate(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<(), PlanError> {
        Ok(checks::relocate(txn, from, to).await?)
    }
}
