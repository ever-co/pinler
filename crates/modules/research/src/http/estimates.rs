// SPDX-License-Identifier: Apache-2.0
//! Estimates: what one run of an operation would use of the supplier, with what earlier runs of its series cost, kept
//! for the project. Estimating calls no supplier.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Body, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_research_api::UNKNOWN_OPERATION;
use uuid::Uuid;

use super::{Opened, open};
use crate::estimates;
use crate::supplier::{Asked, Supplier};
use crate::views::{EstimateView, ResearchRequest};

/// Save a project estimate of the planned supplier usage
///
/// Whether a run counts against the month, how many supplier calls it plans, and what earlier runs of its series cost
/// when they all name one currency.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/estimates",
    operation_id = "estimateCost",
    tag = "Reports",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = ResearchRequest,
    responses((status = 201, description = "The saved estimate.", body = EstimateView))
)]
pub(crate) async fn estimate_cost(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(request): Body<ResearchRequest>,
) -> ApiResult<(StatusCode, Json<EstimateView>)> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    txn.rollback().await?;
    let asked = Asked::from(request);
    let scope = TenantScope::of(&caller);
    let supplier = Supplier::named(&cx, &scope, &asked.provider).await?;
    let supplier = supplier.filter(|supplier| supplier.offer(&asked.capability).is_some());
    let supplier = supplier.ok_or_else(|| Problem::bad_request(UNKNOWN_OPERATION))?;
    let call = cx.call(&caller.workspace);
    let kept = estimates::make(&cx, &call, &project, &supplier, asked).await?;
    Ok((StatusCode::CREATED, Json(kept.into())))
}

/// Read saved cost estimates for the project, newest first
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/estimates",
    operation_id = "listEstimates",
    tag = "Reports",
    params(("id" = Uuid, Path, description = "The project."), Paging),
    responses((status = 200, description = "The estimates of the project, the newest first.", body = Vec<EstimateView>))
)]
pub(crate) async fn list_estimates(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Query(paging): Query<Paging>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<EstimateView>>> {
    let Opened { txn, .. } = open(&cx, &caller, id).await?;
    let rows = estimates::page(&txn, id, (paging.limit(), paging.offset())).await?;
    txn.rollback().await?;
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}
