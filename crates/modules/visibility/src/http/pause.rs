// SPDX-License-Identifier: Apache-2.0
//! Pausing a project and resuming it. A paused project keeps its prompts, engines and answers, and calls no supplier.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{Opened, open};
use crate::pausing;
use crate::store::pauses::paused_since;

const PAUSED: &str = "This project is paused, so nothing is asked. Resume it first.";

/// Whether the project is paused.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PauseView {
    /// Since when it is paused; empty while it is tracked.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub(crate) paused_at: Option<OffsetDateTime>,
}

/// Refuses what would call a supplier for a paused project.
pub(super) async fn refuse_while_paused(opened: &Opened) -> ApiResult<()> {
    if paused_since(&opened.txn, opened.project).await?.is_some() {
        return Err(Problem::conflict("project_paused", PAUSED).into());
    }
    Ok(())
}

pub(crate) fn pause_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("pause_visibility"))
        .undone_by(Undo::by(ToolName::from_static("resume_visibility")))
        .no_outside_text()
        .description("Pause the tracking of a project in answer engines. It keeps its prompts, engines and answers; until it resumes no engine is asked, no answer is read by a model and nothing is spent.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn resume_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("resume_visibility"))
        .undone_by(Undo::by(ToolName::from_static("pause_visibility")))
        .no_outside_text()
        .description("Resume the tracking of a paused project: its engines are asked again on their schedule, which spends money with their suppliers, and the answers and imports that waited are read.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
}

/// Pause the tracking of a project
///
/// The samples ahead are taken back. A question already sent to an engine cannot be taken back; the answer of a slow one
/// is collected when the project resumes within a day.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/visibility/pause",
    operation_id = "pauseVisibility",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The project is paused.", body = PauseView))
)]
pub(crate) async fn pause_visibility(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<PauseView>> {
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    pausing::start(&cx, &txn, project).await?;
    let paused_at = paused_since(&txn, project).await?;
    txn.commit().await?;
    Ok(Json(PauseView { paused_at }))
}

/// Resume the tracking of a project
///
/// Its engines are asked again on their schedule, and what waited during the pause is read, imported and labelled.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/visibility/resume",
    operation_id = "resumeVisibility",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The project is tracked again.", body = PauseView))
)]
pub(crate) async fn resume_visibility(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<PauseView>> {
    let Opened { txn, project, .. } = open(&cx, &caller, id).await?;
    pausing::end(&cx, &txn, project).await?;
    txn.commit().await?;
    Ok(Json(PauseView { paused_at: None }))
}
