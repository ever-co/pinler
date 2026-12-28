// SPDX-License-Identifier: Apache-2.0
//! Asks for a pitch written by the model the workspace connected. The answer comes later, as a draft on the pitch.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::Deserialize;
use utoipa::ToSchema;
use uuid::Uuid;

use super::approval::Taken;
use super::open;
use super::pitches::conflict;
use crate::domain::pitches::kinds::PitchState;
use crate::domain::pitches::refusals::closed_message;
use crate::domain::pitches::view::PitchView;
use crate::neighbours::{profile, writer};
use crate::pitches::writes::ask;
use crate::pitches::{label_of, view};
use crate::threads::unanswerable;

/// What the demo says instead of asking a model.
pub(super) const NOT_IN_DEMO: &str =
    "The demo does not write with AI. Open your own workspace to use a connected writer.";
const NO_PROFILE: &str =
    "Save a product profile first, so Pinler knows what the pitch can say about it.";
const APPROVED: &str = "This pitch is approved, so Pinler does not write over it. Edit it to make it a draft again, then ask.";

pub(crate) fn write_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("write_pitch"))
        .changes(super::shown::pitch("Lets a model write this pitch."))
        .description("Ask Pinler to write the pitch with a writing model the workspace connected (list_content_writers). It spends tokens on that account, so ask the person first. Needs a product profile. Read the pitch with get_pitch until writing is done or failed.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
}

/// The writing model to ask.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = PitchWriteInput)]
pub(crate) struct WriteInput {
    /// The id of a writing model the workspace connected.
    #[schema(pattern = "^[a-z][a-z0-9-]{1,63}$")]
    writer_id: String,
}

/// Ask Pinler to write a pitch
///
/// Queues the pitch for a writing model the workspace connected with its own key, which spends tokens on that account.
/// Needs a product profile. Read the pitch until writing is done or failed. Asking again while it is being written changes
/// nothing. An approved pitch is not written over: edit it first. Approving or skipping the pitch drops a write that has
/// not started. An answer is written only for a thread whose latest reply asks for nothing the person must decide.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/pitches/{pitchId}/write",
    operation_id = "writePitch",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("pitchId" = Uuid, Path, description = "The pitch.")
    ),
    request_body = WriteInput,
    responses((status = 202, description = "Successful response.", body = PitchView))
)]
pub(crate) async fn write_pitch(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, pitch_id)): Path<(Uuid, Uuid)>,
    Body(input): Body<WriteInput>,
) -> ApiResult<(StatusCode, Json<PitchView>)> {
    let opened = open(&cx, &caller, id).await?;
    let profile = profile(&cx, &opened.scope, &opened.call, opened.id).await?;
    if profile.is_none() {
        return Err(conflict(NO_PROFILE).into());
    }
    writer(&cx, &opened.scope, &input.writer_id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let taken = Taken::take(&txn, &opened, pitch_id).await?;
    let (row, page) = (&taken.row, label_of(&taken.prospect));
    if !row.state.is_open() {
        return Err(conflict(closed_message(row.state)).into());
    }
    taken.refuse_unpitchable()?;
    if row.state == PitchState::Approved {
        return Err(conflict(APPROVED).into());
    }
    if let Some(refusal) = unanswerable(&txn, row).await? {
        return Err(conflict(refusal).into());
    }
    let is_busy = row.writing.as_ref().is_some_and(|last| last.0.is_busy());
    if is_busy {
        txn.rollback().await?;
        return Ok((StatusCode::ACCEPTED, Json(view(taken.row, page))));
    }
    let asked = ask(&cx, &txn, row, input.writer_id).await?;
    txn.commit().await?;
    Ok((StatusCode::ACCEPTED, Json(view(asked, page))))
}
