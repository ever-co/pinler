// SPDX-License-Identifier: Apache-2.0
//! The writing queue of a project.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_http::{ApiResult, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use uuid::Uuid;

use super::{Opened, PAGES, open};
use crate::attempts::latest_of;
use crate::headlines::{Page, counts, queue};
use crate::settings::find;
use crate::views::QueueView;

pub(super) fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_content_queue"))
        .description("Read the writing queue in the order articles will be written, with the pace and how many headlines are in each state.")
        .hints(ToolHints::reads())
        .differs("limit", PAGES)
        .differs("offset", PAGES)
        .rename(Member::path("id"), "projectId")
}

/// Read the writing queue in the order articles will be written
///
/// The headline being written comes first, then prioritized headlines, then the others in the order they were scheduled.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/content/queue",
    operation_id = "getContentQueue",
    tag = "Content",
    params(("id" = Uuid, Path, description = "The project."), Paging),
    responses((status = 200, description = "Successful response.", body = QueueView))
)]
pub(super) async fn get_content_queue(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(paging): Query<Paging>,
) -> ApiResult<Json<QueueView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let settings = find(&txn, project.id).await?;
    let page = Page {
        limit: paging.limit(),
        offset: paging.offset(),
    };
    let rows = queue(&txn, project.id, page).await?;
    let shown: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let attempts = latest_of(&txn, &shown).await?;
    let counts = counts(&txn, project.id).await?;
    txn.rollback().await?;
    Ok(Json(QueueView::of(
        &settings,
        counts,
        rows,
        attempts,
        page.offset,
    )))
}
