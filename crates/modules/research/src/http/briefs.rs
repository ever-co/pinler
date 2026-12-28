// SPDX-License-Identifier: Apache-2.0
//! Briefs: a completed run kept for planning and handoff, with what it found.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiError, ApiResult, Body, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_research_api::run_not_found;
use uuid::Uuid;

use super::{Opened, open};
use crate::briefs::{self, NewBrief};
use crate::runs;
use crate::tables::run::Status;
use crate::views::{BriefRequest, BriefView};

/// The sentence of a brief of a run that has not completed.
const NOT_COMPLETED: &str = "A completed research run is required.";

/// Save an evidence-linked brief from a completed run
///
/// A run has one brief: asking again answers the brief it has.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/briefs",
    operation_id = "createBrief",
    tag = "Plans",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = BriefRequest,
    responses((status = 201, description = "The brief of the run.", body = BriefView))
)]
pub(crate) async fn create_brief(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(request): Body<BriefRequest>,
) -> ApiResult<(StatusCode, Json<BriefView>)> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let found = runs::find(&txn, id, request.run_id).await?;
    let Some(run) = found else {
        txn.rollback().await?;
        return Err(run_not_found().into());
    };
    if run.status != Status::Completed {
        txn.rollback().await?;
        return Err(Problem::conflict("run_not_completed", NOT_COMPLETED).into());
    }
    let new = NewBrief {
        id: cx.ids().next(),
        project: id,
        run: run.id,
        title: format!("{} · {} research brief", project.name, run.capability),
        at: cx.now(),
    };
    let workspace = TenantScope::of(&caller).workspace().0;
    let kept = briefs::keep(&txn, workspace, new).await?;
    let kept = kept.ok_or_else(|| ApiError::internal("a stored brief could not be read"))?;
    txn.commit().await?;
    Ok((StatusCode::CREATED, Json(BriefView::of(kept, &run))))
}

/// Retrieve project briefs for planning and handoff
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/briefs",
    operation_id = "listBriefs",
    tag = "Plans",
    params(("id" = Uuid, Path, description = "The project."), Paging),
    responses((status = 200, description = "The briefs of the project, the newest first.", body = Vec<BriefView>))
)]
pub(crate) async fn list_briefs(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Query(paging): Query<Paging>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<BriefView>>> {
    let Opened { txn, .. } = open(&cx, &caller, id).await?;
    let rows = briefs::page(&txn, id, (paging.limit(), paging.offset())).await?;
    let ids = rows.iter().map(|row| row.run_id).collect();
    let found = runs::with_ids(&txn, id, ids).await?;
    txn.rollback().await?;
    let by_id: HashMap<Uuid, _> = found.into_iter().map(|run| (run.id, run)).collect();
    let shown = rows.into_iter().filter_map(|row| {
        let run = by_id.get(&row.run_id)?;
        Some(BriefView::of(row, run))
    });
    Ok(Json(shown.collect()))
}
