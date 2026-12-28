// SPDX-License-Identifier: Apache-2.0
//! Starting a run, reading runs, and the price of a run before it starts.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_answer_via_research::PRICES;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiError, ApiResult, Body, Paging, Path, Query, SentKey};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_research_api::run_not_found;
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;

use super::{Opened, open};
use crate::cost::{historical, most_of, most_usd};
use crate::runs;
use crate::series::is_series;
use crate::starts::{self, InDemo, Start, series_for, usable};
use crate::supplier::Asked;
use crate::views::{PriceView, ResearchRequest, RunStatusView, RunView};

/// The sentence of a series that is no series.
const INVALID_SERIES: &str = "Invalid series.";
/// The sentence of a filter of runs that names no state or no supplier.
const INVALID_FILTER: &str = "Invalid run filter.";

/// Which runs of a project to list.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct RunsQuery {
    /// Stable series fingerprint from a research run.
    #[param(pattern = "^[a-f0-9]{64}$")]
    series: Option<String>,
}

/// The state and the supplier of the runs to list, so a list filters every run of the project and not one page.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct RunFilters {
    /// Only the runs in this state.
    #[param(inline)]
    status: Option<RunStatusView>,
    /// Only the runs of this supplier.
    #[param(min_length = 1, max_length = 96, pattern = "^[a-z0-9][a-z0-9.-]*$")]
    provider: Option<String>,
}

impl From<ResearchRequest> for Asked {
    fn from(request: ResearchRequest) -> Self {
        Self {
            provider: request.provider_id,
            capability: request.capability,
            input: request.input,
        }
    }
}

/// Queue a research operation
///
/// The run is checked against its supplier, stored queued and collected in the background. Read it again for its
/// findings. External suppliers can incur usage charges.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/runs",
    operation_id = "startRun",
    tag = "Runs",
    params(
        ("id" = Uuid, Path, description = "The project."),
        (
            "Idempotency-Key" = Option<String>,
            Header,
            description = "Reuse to retrieve an already submitted run with identical inputs.",
            min_length = 1,
            max_length = 160,
            pattern = "^[A-Za-z0-9_:.\\-]+$",
            nullable = false,
        ),
    ),
    request_body = ResearchRequest,
    responses((status = 202, description = "The queued run, or the run of a repeated key as it is now.", body = RunView))
)]
pub(crate) async fn start_run(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    SentKey(key): SentKey,
    Path(id): Path<Uuid>,
    Body(request): Body<ResearchRequest>,
) -> ApiResult<(StatusCode, Json<RunView>)> {
    let run = start(&cx, &caller, key, id, Asked::from(request)).await?;
    Ok((StatusCode::ACCEPTED, Json(run)))
}

/// Starts a run of a project for a person or an agent, from a request or from a check of the watchlist.
pub(super) async fn start(
    cx: &ModuleContext,
    caller: &Principal,
    key: Option<String>,
    id: Uuid,
    asked: Asked,
) -> ApiResult<RunView> {
    let Opened { txn, project } = open(cx, caller, id).await?;
    txn.rollback().await?;
    let new = Start {
        project,
        key: key.map(|key| format!("user:{key}")),
        asked,
    };
    let run = starts::start(cx, &cx.call(&caller.workspace), new).await?;
    Ok(run.into())
}

/// List research runs
///
/// The runs of a project, the newest first: of one series, in one state or of one supplier, each when named.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/runs",
    operation_id = "listRuns",
    tag = "Runs",
    params(("id" = Uuid, Path, description = "The project."), Paging, RunsQuery, RunFilters),
    responses((status = 200, description = "The runs of the project.", body = Vec<RunView>))
)]
pub(crate) async fn list_runs(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Query(paging): Query<Paging>,
    asked: Result<Query<RunsQuery>, ApiError>,
    filters: Result<Query<RunFilters>, ApiError>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<RunView>>> {
    let Opened { txn, .. } = open(&cx, &caller, id).await?;
    // The page is checked before the project and the series after it, as the old app did.
    let series = asked.ok().map(|Query(asked)| asked.series);
    let series = series.filter(|series| series.as_deref().is_none_or(is_series));
    let Some(series) = series else {
        txn.rollback().await?;
        return Err(Problem::bad_request(INVALID_SERIES).into());
    };
    let Ok(Query(filters)) = filters else {
        txn.rollback().await?;
        return Err(Problem::bad_request(INVALID_FILTER).into());
    };
    let filters = runs::Filters {
        series: series.as_deref(),
        status: filters.status.map(Into::into),
        provider: filters.provider.as_deref(),
    };
    let page = (paging.limit(), paging.offset());
    let rows = runs::page(&txn, id, filters, page).await?;
    txn.rollback().await?;
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

/// Read a research run
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/runs/{runId}",
    operation_id = "getRun",
    tag = "Runs",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("runId" = Uuid, Path, description = "The run.")
    ),
    responses((status = 200, description = "The run with its findings.", body = RunView))
)]
pub(crate) async fn get_run(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, run_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<RunView>> {
    let Opened { txn, .. } = open(&cx, &caller, id).await?;
    let found = runs::find(&txn, id, run_id).await?;
    txn.rollback().await?;
    let row = found.ok_or_else(run_not_found)?;
    Ok(Json(row.into()))
}

/// Price a research run
///
/// What one run of the operation would use of the supplier, and what earlier runs of its series cost. Nothing is
/// stored and no supplier is called.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/runs/price",
    operation_id = "priceResearch",
    tag = "Runs",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = ResearchRequest,
    responses((status = 200, description = "What the run would use.", body = PriceView))
)]
pub(crate) async fn price_research(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(request): Body<ResearchRequest>,
) -> ApiResult<Json<PriceView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    txn.rollback().await?;
    let asked = Asked::from(request);
    let call = cx.call(&caller.workspace);
    let supplier = usable(&cx, &call, &asked, InDemo::Priced).await?;
    let scope = TenantScope::of(&caller);
    let plan = supplier.plan(&cx, &call, asked.request(&project)).await?;
    let series = series_for(&project, &supplier, &asked);
    let txn = cx.txn(&scope).await?;
    let costs = runs::recent_costs(&txn, id, &series).await?;
    txn.rollback().await?;
    let most_usd = most_usd(&plan, &asked.provider, PRICES);
    Ok(Json(PriceView {
        provider_id: asked.provider,
        capability: asked.capability,
        series,
        metered_runs: plan.metered_runs,
        planned_calls: plan.planned_calls,
        most: most_of(&plan),
        most_usd,
        cost: historical(costs),
    }))
}
