// SPDX-License-Identifier: Apache-2.0
//! What happens to the checks and to the choice of models when a workspace is exported, erased or moved. A visitor who
//! signs up keeps no key, so nothing a check found about one goes along, and a visitor cannot choose a model.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::Txn;
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};

use crate::checks;
use crate::models::table as models;

pub(crate) struct ChecksPlan;

#[async_trait]
impl DataPlan for ChecksPlan {
    fn tables(&self) -> Vec<TableName> {
        vec![checks::TABLE, models::TABLE]
    }

    fn personal(&self) -> Personal {
        Personal::Nothing("It keeps which services a workspace uses and how their last check went.")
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
        for choice in models::all_of(txn, workspace).await? {
            let row = serde_json::to_value(choice)?;
            sink.row(&models::TABLE, row).await?;
        }
        Ok(())
    }

    async fn erase(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
    ) -> Result<(), PlanError> {
        checks::erase(txn, workspace).await?;
        Ok(models::erase(txn, workspace).await?)
    }

    async fn relocate(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        from: WorkspaceId,
        _: WorkspaceId,
    ) -> Result<(), PlanError> {
        checks::erase(txn, from).await?;
        Ok(models::erase(txn, from).await?)
    }
}
