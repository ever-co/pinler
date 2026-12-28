// SPDX-License-Identifier: Apache-2.0
//! Two completed runs of one series side by side. What changed between them is read from their findings by the caller,
//! because a run may hold two findings with the same name and address, and both count.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_research_api::run_not_found;
use uuid::Uuid;

use super::{Opened, open};
use crate::runs;
use crate::tables::run::Status;
use crate::views::ComparisonView;

const SAME_RUN: &str = "Choose two different completed runs.";
const NOT_COMPARABLE: &str = "Comparisons require completed measurements of the same series.";

/// Compare two completed measurements
///
/// The series, provider, collection method, market and stable selectors must match.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/runs/{runId}/compare/{baselineId}",
    operation_id = "compareRuns",
    tag = "Runs",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("runId" = Uuid, Path, description = "The run."),
        ("baselineId" = Uuid, Path, description = "The earlier run it is compared with.")
    ),
    responses((status = 200, description = "Both runs with their findings.", body = ComparisonView))
)]
pub(crate) async fn compare_runs(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, run_id, baseline_id)): Path<(Uuid, Uuid, Uuid)>,
) -> ApiResult<Json<ComparisonView>> {
    let Opened { txn, .. } = open(&cx, &caller, id).await?;
    if run_id == baseline_id {
        txn.rollback().await?;
        return Err(Problem::bad_request(SAME_RUN).into());
    }
    let current = runs::find(&txn, id, run_id).await?;
    let baseline = runs::find(&txn, id, baseline_id).await?;
    txn.rollback().await?;
    let current = current.ok_or_else(run_not_found)?;
    let baseline = baseline.ok_or_else(run_not_found)?;
    let both_completed =
        current.status == Status::Completed && baseline.status == Status::Completed;
    if !both_completed || current.series != baseline.series {
        return Err(Problem::conflict("runs_not_comparable", NOT_COMPARABLE).into());
    }
    Ok(Json(ComparisonView {
        series: current.series.clone(),
        current: current.into(),
        baseline: baseline.into(),
    }))
}
