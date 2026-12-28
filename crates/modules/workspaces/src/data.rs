// SPDX-License-Identifier: Apache-2.0
//! What happens to the keys of a workspace when it is exported, erased or moved. Members and invitations go with the row
//! of their workspace, by the rules of the database.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::Txn;
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};
use sea_orm::ActiveEnum as _;
use sea_orm::entity::prelude::*;
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::tables::key;

const KEYS: TableName = TableName::from_static("workspaces_integration_keys");

pub(crate) struct KeysPlan;

#[async_trait]
impl DataPlan for KeysPlan {
    fn tables(&self) -> Vec<TableName> {
        vec![
            KEYS,
            TableName::from_static("workspaces_members"),
            TableName::from_static("workspaces_invitations"),
            TableName::from_static("workspaces_key_digests"),
        ]
    }

    fn personal(&self) -> Personal {
        Personal::Nothing(
            "Members and guests of a workspace use Pinler. They are no contacts of a project.",
        )
    }

    /// A key without its digest, which lives in a table of its own.
    async fn export(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        let keys = key::Entity::find()
            .filter(key::Column::WorkspaceId.eq(workspace.uuid()))
            .all(txn.conn())
            .await?;
        for one in keys {
            sink.row(&KEYS, key_row(&one)?).await?;
        }
        Ok(())
    }

    /// The digest of a key goes with it, by the rules of the database.
    async fn erase(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
    ) -> Result<(), PlanError> {
        key::Entity::delete_many()
            .filter(key::Column::WorkspaceId.eq(workspace.uuid()))
            .exec(txn.conn())
            .await?;
        Ok(())
    }

    /// Keys are not moved: a key acts in the workspace it was made for and never in another. They stay with the old
    /// workspace and end with it.
    async fn relocate(
        &self,
        _: &ModuleContext,
        _: &Txn,
        _: WorkspaceId,
        _: WorkspaceId,
    ) -> Result<(), PlanError> {
        Ok(())
    }
}

fn moment(at: OffsetDateTime) -> Result<String, PlanError> {
    at.format(&Rfc3339).map_err(PlanError::new)
}

fn key_row(one: &key::Model) -> Result<Value, PlanError> {
    let revoked_at = match one.revoked_at {
        Some(at) => Value::String(moment(at)?),
        None => Value::Null,
    };
    Ok(json!({
        "id": one.id,
        "workspace_id": one.workspace_id,
        "person_id": one.person_id,
        "name": one.name,
        "scope": one.scope.to_value(),
        "created_at": moment(one.created_at)?,
        "ends_at": moment(one.ends_at)?,
        "revoked_at": revoked_at,
        "approval_by": one.approval_by,
    }))
}

#[cfg(test)]
mod tests;
