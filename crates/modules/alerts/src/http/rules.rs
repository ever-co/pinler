// SPDX-License-Identifier: Apache-2.0
//! The channels and the rules of a project.

use std::sync::Arc;

use axum::extract::State;
use axum::{Extension, Json};
use ever_pinler_auth::SignedIn;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiError, ApiResult, Body, Path};
use ever_pinler_module_api::{AlertKinds, ModuleContext};
use uuid::Uuid;

use super::input::{AlertRuleInput, AlertRuleState, OpenRuleInput};
use super::views::AlertRuleView;
use super::{Opened, open, unavailable};
use crate::channels::{self, AlertSinkView};
use crate::rules::{self, Wanted};

/// The sentence of a rule that is not one of the project.
const NO_RULE: &str = "Alert rule was not found.";

/// List alert destinations granted to the tenant
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/alert-sinks",
    operation_id = "listAlertSinks",
    tag = "Plans",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Project-scoped result.", body = Vec<AlertSinkView>))
)]
pub(crate) async fn list_alert_sinks(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<AlertSinkView>>> {
    let Opened { txn, .. } = open(&cx, &caller, id).await?;
    txn.rollback().await?;
    let usable = channels::of_workspace(&cx, caller.workspace.id.uuid()).await;
    Ok(Json(usable.map_err(ApiError::internal)?))
}

/// List enabled and paused project rules
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/alert-rules",
    operation_id = "listAlertRules",
    tag = "Plans",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Project-scoped result.", body = Vec<AlertRuleView>))
)]
pub(crate) async fn list_alert_rules(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<AlertRuleView>>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let found = rules::of_project(&txn, project).await?;
    txn.rollback().await?;
    Ok(Json(found.into_iter().map(AlertRuleView::from).collect()))
}

/// Opt into future qualifying checks for a trigger and sink
///
/// The same kind and channel again give the rule that exists, paused too.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/alert-rules",
    operation_id = "createAlertRule",
    tag = "Plans",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = AlertRuleInput,
    responses((status = 200, description = "Project-scoped result.", body = AlertRuleView))
)]
pub(crate) async fn create_alert_rule(
    State(cx): State<ModuleContext>,
    Extension(kinds): Extension<Arc<AlertKinds>>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<OpenRuleInput>,
) -> ApiResult<Json<AlertRuleView>> {
    let input = input.checked(&kinds)?;
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let usable = channels::is_usable(&cx, caller.workspace.id.uuid(), &input.channel).await;
    if !usable.map_err(ApiError::internal)? {
        txn.rollback().await?;
        return Err(unavailable().into());
    }
    let wanted = Wanted {
        id: cx.ids().next(),
        project,
        kind: &input.kind,
        channel: &input.channel,
        now: cx.now(),
    };
    let saved = rules::create(&txn, wanted).await?;
    txn.commit().await?;
    Ok(Json(saved.into()))
}

/// Enable or pause a project rule
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/alert-rules/{ruleId}/state",
    operation_id = "setAlertRuleState",
    tag = "Plans",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("ruleId" = Uuid, Path, description = "The rule."),
    ),
    request_body = AlertRuleState,
    responses((status = 200, description = "Project-scoped result.", body = AlertRuleView))
)]
pub(crate) async fn set_alert_rule_state(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, rule_id)): Path<(Uuid, Uuid)>,
    Body(input): Body<AlertRuleState>,
) -> ApiResult<Json<AlertRuleView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let Some(found) = rules::find(&txn, project, rule_id).await? else {
        txn.rollback().await?;
        return Err(Problem::not_found(NO_RULE).into());
    };
    let workspace = caller.workspace.id.uuid();
    let usable = !input.enabled
        || channels::is_usable(&cx, workspace, &found.channel)
            .await
            .map_err(ApiError::internal)?;
    if !usable {
        txn.rollback().await?;
        return Err(unavailable().into());
    }
    let saved = rules::set_enabled(&txn, found, input.enabled, cx.now()).await?;
    txn.commit().await?;
    Ok(Json(saved.into()))
}
