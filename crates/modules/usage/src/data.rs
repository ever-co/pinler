// SPDX-License-Identifier: Apache-2.0
//! What happens to the months of a workspace when it is exported, erased or moved.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{Txn, erase_rows};
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};

use crate::months::{self, MONTHS};

pub(crate) struct UsagePlan;

#[async_trait]
impl DataPlan for UsagePlan {
    fn tables(&self) -> Vec<TableName> {
        vec![MONTHS]
    }

    fn personal(&self) -> Personal {
        Personal::Nothing("It keeps how much a workspace used in a month.")
    }

    async fn export(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        for month in months::all_of(txn, workspace).await? {
            sink.row(&MONTHS, serde_json::to_value(month)?).await?;
        }
        Ok(())
    }

    async fn erase(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
    ) -> Result<(), PlanError> {
        Ok(erase_rows(txn, &MONTHS, workspace).await?)
    }

    async fn relocate(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<(), PlanError> {
        Ok(months::relocate(txn, from, to).await?)
    }
}
