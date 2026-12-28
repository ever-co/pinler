// SPDX-License-Identifier: Apache-2.0
//! The estimates as they are stored: what one run of an operation would use, kept for the project.

use ever_pinler_core::contract::Call;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::ApiResult;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::Project;
use sea_orm::{
    ActiveValue, ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _,
    QuerySelect as _,
};
use serde_json::Value;
use uuid::Uuid;

use crate::cost::historical;
use crate::runs;
use crate::starts::series_for;
use crate::supplier::{Asked, Supplier};
use crate::tables::estimate::{self, Column, Entity};

/// Stores what one run of an operation would use of its supplier, with what earlier runs of its series cost. No
/// supplier is called.
pub(crate) async fn make(
    cx: &ModuleContext,
    call: &Call,
    project: &Project,
    supplier: &Supplier,
    asked: Asked,
) -> ApiResult<estimate::Model> {
    let scope = call.scope()?;
    let series = series_for(project, supplier, &asked);
    let txn = cx.txn(&scope).await?;
    let costs = runs::recent_costs(&txn, project.id.0, &series).await?;
    txn.rollback().await?;
    let plan = supplier.plan(cx, call, asked.request(project)).await?;
    let cost = historical(costs).map(|cost| serde_json::to_value(cost).unwrap_or(Value::Null));
    let row = estimate::Model {
        workspace_id: scope.workspace().0,
        id: cx.ids().next(),
        project_id: project.id.0,
        provider_id: asked.provider,
        capability: asked.capability,
        series,
        metered_runs: i32::from(plan.metered_runs),
        planned_calls: plan
            .planned_calls
            .and_then(|calls| i32::try_from(calls).ok()),
        cost,
        created_at: cx.now(),
    };
    let txn = cx.txn(&scope).await?;
    let kept = keep(&txn, row).await?;
    txn.commit().await?;
    Ok(kept)
}

/// Stores an estimate and answers it.
async fn keep(txn: &TenantTxn, row: estimate::Model) -> Result<estimate::Model, DbErr> {
    let active = estimate::ActiveModel {
        workspace_id: ActiveValue::Set(row.workspace_id),
        id: ActiveValue::Set(row.id),
        project_id: ActiveValue::Set(row.project_id),
        provider_id: ActiveValue::Set(row.provider_id.clone()),
        capability: ActiveValue::Set(row.capability.clone()),
        series: ActiveValue::Set(row.series.clone()),
        metered_runs: ActiveValue::Set(row.metered_runs),
        planned_calls: ActiveValue::Set(row.planned_calls),
        cost: ActiveValue::Set(row.cost.clone()),
        created_at: ActiveValue::Set(row.created_at),
    };
    Entity::insert(active)
        .exec_without_returning(txn.conn())
        .await?;
    Ok(row)
}

/// A page of the estimates of a project, the newest first.
pub(crate) async fn page(
    txn: &TenantTxn,
    project: Uuid,
    (limit, offset): (u64, u64),
) -> Result<Vec<estimate::Model>, DbErr> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(Column::ProjectId.eq(project))
        .order_by_desc(Column::CreatedAt)
        .order_by_desc(Column::Id)
        .limit(limit)
        .offset(offset)
        .all(txn.conn())
        .await
}
