// SPDX-License-Identifier: Apache-2.0
//! What happens to the runs, the budgets, the own services, the switch of people search and the connections of a
//! workspace when it is exported, erased or moved.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::Txn;
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};
use ever_pinler_vault::{Sealed, Vault};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use sea_orm::{QuerySelect as _, QueryTrait as _};
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::budgets::table as budget;
use crate::connections::keys_sealed_for;
use crate::connections::table as connection;
use crate::migrations::{BUDGETS, CONNECTIONS, OWN_SERVICES, PEOPLE_SWITCHES, RECIPE_RUNS, RUNS};
use crate::own::table as own;
use crate::people::table as people;
use crate::person::RunsForPerson;
use crate::recipes::table as recipe_run;
use crate::runs::table::{Column, Entity, Model};

pub(crate) struct RunsPlan;

#[async_trait]
impl DataPlan for RunsPlan {
    fn tables(&self) -> Vec<TableName> {
        vec![
            RUNS,
            BUDGETS,
            OWN_SERVICES,
            RECIPE_RUNS,
            PEOPLE_SWITCHES,
            CONNECTIONS,
        ]
    }

    fn personal(&self) -> Personal {
        Personal::Held(Arc::new(RunsForPerson))
    }

    async fn export(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        let runs = Entity::find()
            .filter(Column::WorkspaceId.eq(workspace.uuid()))
            .all(txn.conn())
            .await?;
        for run in runs {
            sink.row(&RUNS, run_row(&run)?).await?;
        }
        let budgets = budget::Entity::find()
            .filter(budget::Column::WorkspaceId.eq(workspace.uuid()))
            .all(txn.conn())
            .await?;
        for budget in budgets {
            sink.row(&BUDGETS, budget_row(&budget)?).await?;
        }
        let services = own::Entity::find()
            .filter(own::Column::WorkspaceId.eq(workspace.uuid()))
            .all(txn.conn())
            .await?;
        for service in services {
            sink.row(&OWN_SERVICES, service_row(&service)?).await?;
        }
        let recipe_runs = recipe_run::Entity::find()
            .filter(recipe_run::Column::WorkspaceId.eq(workspace.uuid()))
            .all(txn.conn())
            .await?;
        for run in recipe_runs {
            sink.row(&RECIPE_RUNS, recipe_run_row(&run)?).await?;
        }
        let switches = people::Entity::find()
            .filter(people::Column::WorkspaceId.eq(workspace.uuid()))
            .all(txn.conn())
            .await?;
        for switch in switches {
            sink.row(&PEOPLE_SWITCHES, switch_row(&switch)?).await?;
        }
        let connections = connection::Entity::find()
            .filter(connection::Column::WorkspaceId.eq(workspace.uuid()))
            .all(txn.conn())
            .await?;
        for connection in connections {
            sink.row(&CONNECTIONS, connection_row(&connection)?).await?;
        }
        Ok(())
    }

    async fn erase(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
    ) -> Result<(), PlanError> {
        Entity::delete_many()
            .filter(Column::WorkspaceId.eq(workspace.uuid()))
            .exec(txn.conn())
            .await?;
        budget::Entity::delete_many()
            .filter(budget::Column::WorkspaceId.eq(workspace.uuid()))
            .exec(txn.conn())
            .await?;
        own::Entity::delete_many()
            .filter(own::Column::WorkspaceId.eq(workspace.uuid()))
            .exec(txn.conn())
            .await?;
        recipe_run::Entity::delete_many()
            .filter(recipe_run::Column::WorkspaceId.eq(workspace.uuid()))
            .exec(txn.conn())
            .await?;
        people::Entity::delete_many()
            .filter(people::Column::WorkspaceId.eq(workspace.uuid()))
            .exec(txn.conn())
            .await?;
        connection::Entity::delete_many()
            .filter(connection::Column::WorkspaceId.eq(workspace.uuid()))
            .exec(txn.conn())
            .await?;
        Ok(())
    }

    async fn relocate(
        &self,
        cx: &ModuleContext,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<(), PlanError> {
        free_taken_keys(txn, from, to).await?;
        Entity::update_many()
            .col_expr(Column::WorkspaceId, Expr::value(to.uuid()))
            .filter(Column::WorkspaceId.eq(from.uuid()))
            .exec(txn.conn())
            .await?;
        recipe_run::Entity::update_many()
            .col_expr(recipe_run::Column::WorkspaceId, Expr::value(to.uuid()))
            .filter(recipe_run::Column::WorkspaceId.eq(from.uuid()))
            .exec(txn.conn())
            .await?;
        relocate_budgets(txn, from, to).await?;
        relocate_switches(txn, from, to).await?;
        relocate_connections(cx.vault(), txn, from, to).await?;
        relocate_services(txn, from, to).await
    }
}

/// Gives a run whose key the workspace it moves to has used as well a key of its own. Both runs are kept with what they
/// cost, and the key goes on naming the run it named there.
async fn free_taken_keys(txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), PlanError> {
    let kept = Entity::find()
        .filter(Column::WorkspaceId.eq(to.uuid()))
        .filter(Column::RequestKey.is_not_null())
        .select_only()
        .column(Column::RequestKey);
    let taken = Entity::find()
        .filter(Column::WorkspaceId.eq(from.uuid()))
        .filter(Column::RequestKey.in_subquery(kept.into_query()))
        .all(txn.conn())
        .await?;
    for run in taken {
        Entity::update_many()
            .col_expr(Column::RequestKey, Expr::value(format!("moved:{}", run.id)))
            .filter(Column::WorkspaceId.eq(from.uuid()))
            .filter(Column::Id.eq(run.id))
            .exec(txn.conn())
            .await?;
    }
    Ok(())
}

/// The connections go along, apart from those to services the workspace they move to connected as well: it keeps its
/// own. Their keys are sealed again for the workspace they move to. Keys that do not open any more, because the sealing
/// key was changed, stay as they are: there as here they count as none until somebody enters them again.
async fn relocate_connections(
    vault: &dyn Vault,
    txn: &Txn,
    from: WorkspaceId,
    to: WorkspaceId,
) -> Result<(), PlanError> {
    let kept = connection::Entity::find()
        .filter(connection::Column::WorkspaceId.eq(to.uuid()))
        .all(txn.conn())
        .await?;
    let kept: Vec<String> = kept.into_iter().map(|one| one.service).collect();
    let of_from = connection::Column::WorkspaceId.eq(from.uuid());
    connection::Entity::delete_many()
        .filter(of_from.clone())
        .filter(connection::Column::Service.is_in(kept))
        .exec(txn.conn())
        .await?;
    let moving = connection::Entity::find()
        .filter(of_from.clone())
        .all(txn.conn())
        .await?;
    for row in moving {
        let Some(sealed) = row.sealed_keys else {
            continue;
        };
        let again = vault.reseal(
            &Sealed(sealed),
            &keys_sealed_for(from),
            &keys_sealed_for(to),
        );
        let Ok(again) = again else {
            continue;
        };
        connection::Entity::update_many()
            .col_expr(connection::Column::SealedKeys, Expr::value(again.0))
            .filter(connection::Column::Id.eq(row.id))
            .exec(txn.conn())
            .await?;
    }
    connection::Entity::update_many()
        .col_expr(connection::Column::WorkspaceId, Expr::value(to.uuid()))
        .filter(of_from)
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// A connection as it leaves: its keys stay behind.
fn connection_row(connection: &connection::Model) -> Result<Value, PlanError> {
    Ok(json!({
        "id": connection.id,
        "workspace_id": connection.workspace_id,
        "service": connection.service,
        "open": connection.open,
        "changed_by": connection.changed_by,
        "changed_at": moment(connection.changed_at)?,
    }))
}

/// The changes of people search go along when the workspace they move to has none: an owner there decided otherwise.
async fn relocate_switches(txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), PlanError> {
    let has_own = people::Entity::find()
        .filter(people::Column::WorkspaceId.eq(to.uuid()))
        .count(txn.conn())
        .await?;
    let of_from = people::Column::WorkspaceId.eq(from.uuid());
    if has_own > 0 {
        let dropped = people::Entity::delete_many().filter(of_from);
        dropped.exec(txn.conn()).await?;
        return Ok(());
    }
    people::Entity::update_many()
        .col_expr(people::Column::WorkspaceId, Expr::value(to.uuid()))
        .filter(of_from)
        .exec(txn.conn())
        .await?;
    Ok(())
}

fn switch_row(switch: &people::Model) -> Result<Value, PlanError> {
    Ok(json!({
        "id": switch.id,
        "workspace_id": switch.workspace_id,
        "turned_on": switch.turned_on,
        "purpose": switch.purpose,
        "changed_by": switch.changed_by,
        "changed_at": moment(switch.changed_at)?,
    }))
}

/// The budgets go along when the workspace they move to has none; otherwise it keeps its own.
async fn relocate_budgets(txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), PlanError> {
    let has_own = budget::Entity::find()
        .filter(budget::Column::WorkspaceId.eq(to.uuid()))
        .count(txn.conn())
        .await?;
    let of_from = budget::Column::WorkspaceId.eq(from.uuid());
    if has_own > 0 {
        let dropped = budget::Entity::delete_many().filter(of_from);
        dropped.exec(txn.conn()).await?;
        return Ok(());
    }
    budget::Entity::update_many()
        .col_expr(budget::Column::WorkspaceId, Expr::value(to.uuid()))
        .filter(of_from)
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// The services go along, apart from those the workspace they move to describes as well: it keeps its own.
async fn relocate_services(txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), PlanError> {
    let kept = own::Entity::find()
        .filter(own::Column::WorkspaceId.eq(to.uuid()))
        .all(txn.conn())
        .await?;
    let kept: Vec<String> = kept.into_iter().map(|service| service.service).collect();
    let of_from = own::Column::WorkspaceId.eq(from.uuid());
    own::Entity::delete_many()
        .filter(of_from.clone())
        .filter(own::Column::Service.is_in(kept))
        .exec(txn.conn())
        .await?;
    own::Entity::update_many()
        .col_expr(own::Column::WorkspaceId, Expr::value(to.uuid()))
        .filter(of_from)
        .exec(txn.conn())
        .await?;
    Ok(())
}

fn recipe_run_row(run: &recipe_run::Model) -> Result<Value, PlanError> {
    let finished_at = run.finished_at.map(moment).transpose()?;
    Ok(json!({
        "id": run.id,
        "workspace_id": run.workspace_id,
        "recipe": run.recipe,
        "input": run.input,
        "sample": run.sample,
        "state": run.state,
        "step": run.step,
        "item": run.item,
        "steps": run.steps,
        "waiting": run.waiting,
        "runs": run.runs,
        "calls": run.calls,
        "cost_usd": run.cost_usd,
        "most_usd": run.most_usd,
        "result": run.result,
        "notes": run.notes,
        "error": run.error,
        "started_by": run.started_by,
        "started_at": moment(run.started_at)?,
        "finished_at": finished_at,
        "keep_until": moment(run.keep_until)?,
    }))
}

fn service_row(service: &own::Model) -> Result<Value, PlanError> {
    Ok(json!({
        "id": service.id,
        "workspace_id": service.workspace_id,
        "service": service.service,
        "files": service.files,
        "changed_at": moment(service.changed_at)?,
        "changed_by": service.changed_by,
    }))
}

fn budget_row(budget: &budget::Model) -> Result<Value, PlanError> {
    Ok(json!({
        "id": budget.id,
        "workspace_id": budget.workspace_id,
        "holder": budget.holder,
        "day_usd": budget.day_usd,
        "month_usd": budget.month_usd,
        "changed_at": moment(budget.changed_at)?,
        "changed_by": budget.changed_by,
    }))
}

fn moment(at: OffsetDateTime) -> Result<String, PlanError> {
    at.format(&Rfc3339).map_err(PlanError::new)
}

pub(crate) fn run_row(run: &Model) -> Result<Value, PlanError> {
    let finished = run.finished_at.map(moment).transpose()?;
    let asked = run.asked_at.map(moment).transpose()?;
    let work_until = run.work_until.map(moment).transpose()?;
    Ok(json!({
        "id": run.id,
        "workspace_id": run.workspace_id,
        "tool": run.tool,
        "job": run.job,
        "service": run.service,
        "key": run.key,
        "started_by": run.started_by,
        "state": run.state,
        "input": run.input,
        "result": run.result,
        "rows": run.rows,
        "total": run.total,
        "next": run.next,
        "raw": run.raw,
        "cost_usd": run.cost_usd,
        "cost": run.cost,
        "calls": run.calls,
        "work": run.work,
        "error_code": run.error_code,
        "error": run.error,
        "personal": run.personal,
        "started_at": moment(run.started_at)?,
        "finished_at": finished,
        "keep_until": moment(run.keep_until)?,
        "tried": run.tried,
        "next_tools": run.next_tools,
        "left_out": run.left_out,
        "not_kept": run.not_kept,
        "most_usd": run.most_usd,
        "held_usd": run.held_usd,
        "request_key": run.request_key,
        "project_id": run.project_id,
        "what_for": run.what_for,
        "writes": run.writes,
        "is_asking": run.is_asking,
        "asked_at": asked,
        "work_until": work_until,
        "person_gone": run.person_gone,
    }))
}
