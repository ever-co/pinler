// SPDX-License-Identifier: Apache-2.0
//! The operations on budgets: what a workspace and its keys may spend on tools, and what they spent.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::{InPerson, SignedIn};
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::{ApiResult, Body};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote};
use time::OffsetDateTime;

use crate::budgets::table::Model;
use crate::budgets::{self, WORKSPACE, periods, spent};
use crate::runs::starter_of;
use crate::views::{ToolboxBudget, ToolboxBudgetChange, ToolboxLimit};

const RAISE: &str = "Only a person raises a budget or takes a limit away. Ask an owner of the workspace to do it in the settings of the toolbox.";

pub(crate) fn get_budget_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_tool_budget"))
        .no_outside_text()
        .description("Read the most the workspace and each of its keys may spend on tools in a day and in a month, with what the workspace spent today and this month, in US dollars.")
        .hints(ToolHints::reads())
}

pub(crate) fn set_budget_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("set_tool_budget"))
        .no_outside_text()
        .description("Set the most the workspace, or one of its integration keys, may spend on tools in a day and in a month, in US dollars. A run that could pass a budget is refused before it starts. An agent sets a first limit or a lower one. To raise a limit, or to leave it out and so take it away, is refused: the person then does it in the settings of the toolbox.")
        .hints(hints)
}

/// Read the budget of tools
#[utoipa::path(
    get,
    path = "/v1/toolbox/budget",
    operation_id = "getToolBudget",
    responses((status = 200, description = "The budgets and what was spent.", body = ToolboxBudget))
)]
pub(crate) async fn get_budget(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
) -> ApiResult<Json<ToolboxBudget>> {
    let txn = cx.txn(&caller.scope()).await?;
    let budget = budget_of(&txn, cx.now()).await?;
    txn.rollback().await?;
    Ok(Json(budget))
}

/// Set the budget of tools
#[utoipa::path(
    put,
    path = "/v1/toolbox/budget",
    operation_id = "setToolBudget",
    request_body = ToolboxBudgetChange,
    responses((status = 200, description = "The budgets and what was spent.", body = ToolboxBudget))
)]
pub(crate) async fn set_budget(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    by: InPerson,
    Body(change): Body<ToolboxBudgetChange>,
) -> ApiResult<Json<ToolboxBudget>> {
    let limits = [("dayUsd", change.day_usd), ("monthUsd", change.month_usd)];
    let wrong = limits
        .iter()
        .filter(|(_, limit)| limit.is_some_and(|usd| !usd.is_finite() || usd < 0.0));
    let problems: Vec<FieldProblem> = wrong
        .map(|(name, _)| FieldProblem {
            path: (*name).to_owned(),
            message: "must be zero or more".to_owned(),
        })
        .collect();
    if !problems.is_empty() {
        return Err(Problem::invalid("Check the budget.", problems).into());
    }
    let holder = change
        .key
        .map_or_else(|| WORKSPACE.to_owned(), |key| format!("key:{key}"));
    let budget = Model {
        id: cx.ids().next(),
        workspace_id: caller.0.workspace.id.uuid(),
        holder,
        day_usd: change.day_usd,
        month_usd: change.month_usd,
        changed_at: cx.now(),
        changed_by: starter_of(&caller.0),
    };
    let txn = cx.txn(&caller.scope()).await?;
    if budgets::is_raise(&txn, &budget).await? && !by.0 {
        txn.rollback().await?;
        return Err(Problem::forbidden("person_required", RAISE).into());
    }
    budgets::set(&txn, budget).await?;
    let answer = budget_of(&txn, cx.now()).await?;
    txn.commit().await?;
    Ok(Json(answer))
}

async fn budget_of(txn: &TenantTxn, now: OffsetDateTime) -> Result<ToolboxBudget, DbErr> {
    let (day, month) = periods(now);
    let limits = budgets::all(txn).await?;
    Ok(ToolboxBudget {
        limits: limits.into_iter().map(ToolboxLimit::from).collect(),
        spent_today_usd: spent(txn, day, WORKSPACE, None).await?,
        spent_this_month_usd: spent(txn, month, WORKSPACE, None).await?,
    })
}
