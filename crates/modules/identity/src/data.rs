// SPDX-License-Identifier: Apache-2.0
//! A demo's last fill time belongs to that workspace. It is an internal marker, never part of an export or a move.
//! The existing foreign key erases it with the workspace. The fill writes it down in its own transaction, so it is
//! there exactly when the content is.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_core::principal::Workspace;
use ever_pinler_db::Txn;
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};
use sea_orm::ActiveValue::Set;
use sea_orm::EntityTrait as _;
use sea_orm::sea_query::OnConflict;

use crate::tables::demo_state;

pub(crate) struct DemoState;

#[async_trait]
impl DataPlan for DemoState {
    fn tables(&self) -> Vec<TableName> {
        vec![TableName::from_static("identity_demo_state")]
    }

    fn personal(&self) -> Personal {
        Personal::Nothing(
            "Whoever signs in to Pinler is no contact of a project. Their account ends in its own way.",
        )
    }

    async fn export(
        &self,
        _: &ModuleContext,
        _: &Txn,
        _: WorkspaceId,
        _: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        Ok(())
    }

    async fn erase(&self, _: &ModuleContext, _: &Txn, _: WorkspaceId) -> Result<(), PlanError> {
        Ok(())
    }

    async fn relocate(
        &self,
        _: &ModuleContext,
        _: &Txn,
        _: WorkspaceId,
        _: WorkspaceId,
    ) -> Result<(), PlanError> {
        Ok(())
    }

    async fn demo(
        &self,
        cx: &ModuleContext,
        txn: &Txn,
        workspace: &Workspace,
    ) -> Result<(), PlanError> {
        let filled = demo_state::ActiveModel {
            workspace_id: Set(workspace.id.uuid()),
            filled_at: Set(cx.now()),
        };
        let again = OnConflict::column(demo_state::Column::WorkspaceId)
            .update_column(demo_state::Column::FilledAt)
            .to_owned();
        demo_state::Entity::insert(filled)
            .on_conflict(again)
            .exec_without_returning(txn.conn())
            .await?;
        Ok(())
    }
}
