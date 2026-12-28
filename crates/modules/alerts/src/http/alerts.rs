// SPDX-License-Identifier: Apache-2.0
//! The alerts of a project: the inbox, newest first, reading one, and trying a delivery again.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiError, ApiResult, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_research_api::{Research, RunHeader, RunId};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _};
use serde::Deserialize;
use utoipa::IntoParams;

use super::views::{AlertIdentifier, AlertReadView, ResearchAlertView};
use super::{Opened, open};
use crate::tables::entry;
use crate::{channels, deliver, rules};

/// The sentence of an alert that is not one of the project.
const NO_ALERT: &str = "Alert was not found.";
/// The sentence of an alert that cannot be sent again.
const NOT_AGAIN: &str = "Enable the rule and its granted external sink before retrying delivery.";

/// The alerts this caller sees: those of the project, and of those for one person only their own.
fn seen_by(caller: &Principal) -> Condition {
    let person = caller.person().map(|person| person.id.uuid());
    let of_everybody = Condition::any().add(entry::Column::PersonId.is_null());
    of_everybody.add_option(person.map(|person| entry::Column::PersonId.eq(person)))
}

/// Which alerts.
#[derive(Debug, Clone, Copy, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub(crate) struct Which {
    /// Only this alert, whatever page it is on.
    #[param(required = false, nullable = false)]
    alert_id: Option<Uuid>,
}

/// Read project alerts and their source run identifiers
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/alerts",
    operation_id = "listResearchAlerts",
    tag = "Plans",
    params(("id" = Uuid, Path, description = "The project."), Which, Paging<25>),
    responses((status = 200, description = "Project-scoped result.", body = Vec<ResearchAlertView>))
)]
pub(crate) async fn list_research_alerts(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    which: Result<Query<Which>, ApiError>,
    paging: Result<Query<Paging<25>>, ApiError>,
) -> ApiResult<Json<Vec<ResearchAlertView>>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let asked = paging.and_then(|Query(paging)| which.map(|Query(which)| (which, paging)));
    let (which, paging) = match asked {
        Ok(asked) => asked,
        Err(refused) => {
            txn.rollback().await?;
            return Err(refused);
        }
    };
    let of_project = entry::Entity::find()
        .filter(entry::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(entry::Column::ProjectId.eq(project))
        .filter(seen_by(&caller))
        .order_by_desc(entry::Column::CreatedAt)
        .order_by_desc(entry::Column::Id);
    let asked = match which.alert_id {
        Some(alert) => of_project.filter(entry::Column::Id.eq(alert)),
        None => of_project.offset(paging.offset()).limit(paging.limit()),
    };
    let rows = asked.all(txn.conn()).await?;
    txn.rollback().await?;
    let runs = runs_of(&cx, &caller, &rows).await;
    let shown = rows
        .into_iter()
        .map(|row| ResearchAlertView::of(row, &runs));
    Ok(Json(shown.collect()))
}

/// What `research` says about the runs of these alerts. An alert keeps its place without it: when `research` is not
/// there, its run fields are null.
async fn runs_of(
    cx: &ModuleContext,
    caller: &Principal,
    rows: &[entry::Model],
) -> HashMap<RunId, RunHeader> {
    let mut ids: Vec<RunId> = rows
        .iter()
        .filter_map(|row| row.run_id)
        .map(RunId)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return HashMap::new();
    }
    let scope = TenantScope::of(caller);
    let Ok(research) = cx.service::<dyn Research>(&scope).await else {
        return HashMap::new();
    };
    let call = cx.call(&caller.workspace);
    let Ok(headers) = research.runs(&call, ids).await else {
        return HashMap::new();
    };
    headers
        .into_iter()
        .map(|header| (header.id, header))
        .collect()
}

/// One alert of the project that this caller sees.
async fn alert_of(
    txn: &TenantTxn,
    caller: &Principal,
    project: Uuid,
    id: Uuid,
) -> ApiResult<entry::Model> {
    let found = entry::Entity::find_by_id(id)
        .filter(entry::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(entry::Column::ProjectId.eq(project))
        .filter(seen_by(caller))
        .one(txn.conn())
        .await?;
    found.ok_or_else(|| Problem::not_found(NO_ALERT).into())
}

/// Mark an alert read for the project
///
/// The first time it was read stays.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/alerts/{alertId}/read",
    operation_id = "markResearchAlertRead",
    tag = "Plans",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("alertId" = Uuid, Path, description = "The alert."),
    ),
    responses((status = 200, description = "Project-scoped result.", body = AlertReadView))
)]
pub(crate) async fn mark_research_alert_read(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, alert)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<AlertReadView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let found = alert_of(&txn, &caller, project, alert).await?;
    if let Some(read_at) = found.read_at {
        txn.rollback().await?;
        return Ok(Json(AlertReadView { id: alert, read_at }));
    }
    let now = cx.now();
    let mut row: entry::ActiveModel = found.into();
    row.read_at = Set(Some(now));
    row.updated_at = Set(now);
    deliver::change(&txn, row).await?;
    txn.commit().await?;
    Ok(Json(AlertReadView {
        id: alert,
        read_at: now,
    }))
}

/// Retry a failed delivery using the same event identifier
///
/// Only an alert of an enabled rule to a channel outside of Pinler the workspace may use is sent again, and only when
/// it failed or was not sent. Any other alert stays as it is.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/alerts/{alertId}/retry",
    operation_id = "retryAlertDelivery",
    tag = "Plans",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("alertId" = Uuid, Path, description = "The alert."),
    ),
    responses(
        (status = 200, description = "Project-scoped result.", body = AlertIdentifier),
        (status = 409, description = "The rule is paused, or its channel is the inbox or one the workspace may not use."),
    )
)]
pub(crate) async fn retry_alert_delivery(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, alert)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<AlertIdentifier>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let found = alert_of(&txn, &caller, project, alert).await?;
    let owner = rules::of_alert(&txn, &found).await?;
    let enabled = owner.is_some_and(|owner| owner.enabled);
    let outside = channels::outside(&cx, caller.workspace.id.uuid(), &found.channel).await;
    let outside = outside.map_err(ApiError::internal)?;
    if !enabled || outside.is_none() {
        txn.rollback().await?;
        return Err(Problem::conflict("alert_not_sendable", NOT_AGAIN).into());
    }
    if found.delivery.may_retry() {
        let again = deliver::again(alert, found.updated_at);
        let mut row: entry::ActiveModel = found.into();
        row.delivery = Set(crate::tables::Delivery::Queued);
        row.attempts = Set(0);
        row.updated_at = Set(cx.now());
        deliver::change(&txn, row).await?;
        cx.jobs().add(&txn, again).await?;
    }
    txn.commit().await?;
    Ok(Json(AlertIdentifier { id: alert }))
}
