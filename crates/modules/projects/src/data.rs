// SPDX-License-Identifier: Apache-2.0
//! What happens to the projects of a workspace when it is exported, erased, moved or filled for the demo.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_core::principal::Workspace;
use ever_pinler_db::Txn;
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::tables::{index, ownership, problem, project};

const PROJECTS: TableName = TableName::from_static("projects_projects");
const OWNERSHIP: TableName = TableName::from_static("projects_ownership");
const PROBLEMS: TableName = TableName::from_static("projects_ownership_problems");

pub(crate) struct ProjectsPlan;

#[async_trait]
impl DataPlan for ProjectsPlan {
    fn tables(&self) -> Vec<TableName> {
        vec![
            PROJECTS,
            OWNERSHIP,
            PROBLEMS,
            TableName::from_static("projects_index"),
        ]
    }

    fn personal(&self) -> Personal {
        Personal::Nothing("It keeps the projects and the proofs that a site is theirs.")
    }

    /// The token of a proof stays out: it stands on the site, and an export is no place to copy it from.
    async fn export(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        let of_workspace = workspace.uuid();
        let projects = project::Entity::find()
            .filter(project::Column::WorkspaceId.eq(of_workspace))
            .all(txn.conn())
            .await?;
        for one in projects {
            sink.row(&PROJECTS, project_row(&one)?).await?;
        }
        let proofs = ownership::Entity::find()
            .filter(ownership::Column::WorkspaceId.eq(of_workspace))
            .all(txn.conn())
            .await?;
        for proof in proofs {
            sink.row(&OWNERSHIP, proof_row(&proof)?).await?;
        }
        let problems = problem::Entity::find()
            .filter(problem::Column::WorkspaceId.eq(of_workspace))
            .all(txn.conn())
            .await?;
        for one in problems {
            sink.row(&PROBLEMS, problem_row(&one)).await?;
        }
        Ok(())
    }

    /// The rows about a project go with it, by the rules of the database.
    async fn erase(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
    ) -> Result<(), PlanError> {
        project::Entity::delete_many()
            .filter(project::Column::WorkspaceId.eq(workspace.uuid()))
            .exec(txn.conn())
            .await?;
        Ok(())
    }

    async fn relocate(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<(), PlanError> {
        let (from, to) = (from.uuid(), to.uuid());
        project::Entity::update_many()
            .col_expr(project::Column::WorkspaceId, Expr::value(to))
            .filter(project::Column::WorkspaceId.eq(from))
            .exec(txn.conn())
            .await?;
        index::Entity::update_many()
            .col_expr(index::Column::WorkspaceId, Expr::value(to))
            .filter(index::Column::WorkspaceId.eq(from))
            .exec(txn.conn())
            .await?;
        ownership::Entity::update_many()
            .col_expr(ownership::Column::WorkspaceId, Expr::value(to))
            .filter(ownership::Column::WorkspaceId.eq(from))
            .exec(txn.conn())
            .await?;
        problem::Entity::update_many()
            .col_expr(problem::Column::WorkspaceId, Expr::value(to))
            .filter(problem::Column::WorkspaceId.eq(from))
            .exec(txn.conn())
            .await?;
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

fn moment(at: OffsetDateTime) -> Result<String, PlanError> {
    at.format(&Rfc3339).map_err(PlanError::new)
}

fn later_moment(at: Option<OffsetDateTime>) -> Result<Value, PlanError> {
    let Some(at) = at else {
        return Ok(Value::Null);
    };
    Ok(Value::String(moment(at)?))
}

fn project_row(one: &project::Model) -> Result<Value, PlanError> {
    Ok(json!({
        "id": one.id,
        "workspace_id": one.workspace_id,
        "name": one.name,
        "domain": one.domain,
        "market": one.market,
        "language": one.language,
        "time_zone": one.time_zone,
        "created_at": moment(one.created_at)?,
    }))
}

fn proof_row(proof: &ownership::Model) -> Result<Value, PlanError> {
    let method = proof.method.map(|method| method.to_value());
    Ok(json!({
        "project_id": proof.project_id,
        "workspace_id": proof.workspace_id,
        "method": method,
        "proven_at": later_moment(proof.proven_at)?,
        "seen_at": later_moment(proof.seen_at)?,
        "checked_at": later_moment(proof.checked_at)?,
        "created_at": moment(proof.created_at)?,
    }))
}

fn problem_row(one: &problem::Model) -> Value {
    json!({
        "project_id": one.project_id,
        "position": one.position,
        "workspace_id": one.workspace_id,
        "text": one.text,
    })
}

#[cfg(test)]
mod tests;
