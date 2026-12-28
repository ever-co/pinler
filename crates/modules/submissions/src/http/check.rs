// SPDX-License-Identifier: Apache-2.0
//! Checking where a sent entry stands now.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolNote};
use uuid::Uuid;

use super::entries::{Shown, not_found};
use super::prepare::reads_the_destination;
use super::{Opened, open};
use crate::build::Readers;
use crate::entries::find;
use crate::entry_views::SubmissionView;

pub(crate) fn check_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("check_submission"))
        .changes(super::shown::entry("Checks this entry again."))
        .description("Read where a sent entry stands now. A merged pull request or completed issue moves the entry to accepted, a closed one to declined, and a request for changes or a maintainer comment to needs_you. A server published to the MCP registry moves to listed once the registry shows it, and to removed if the registry deletes it. A directory listing page moves to listed once it mentions the product, and to removed if the page goes away. For a listing page it also records the first link on the page to the website or repository of the product, with its rel words such as nofollow, ugc or sponsored, as detail.link, and detail.indexable, false when the page asks search engines not to index it, on the listed event and on a linked event whenever either changes. Pinler also checks sent entries on a schedule.")
        .hints(reads_the_destination().idempotent(true))
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
}

/// Check where a sent entry stands on GitHub, on the MCP registry or on a listing page
///
/// Reads the pull request or issue the entry was sent as. A merged pull request, or an issue closed as completed, moves
/// it to accepted; any other close moves it to declined; a request for changes or a maintainer's last comment moves it
/// to needs_you. For a server published to the MCP registry, an active listing moves it to listed, and a listing the
/// registry deleted or no longer has moves a listed entry to removed. A directory listing page that mentions the
/// product's name, website or repository moves the entry to listed, and a listed page that answers 404 or 410 moves it
/// to removed. Sent entries are also checked on a schedule.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/submissions/{submissionId}/check",
    operation_id = "checkSubmission",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("submissionId" = Uuid, Path, description = "The submission."),
    ),
    responses((status = 200, description = "Successful response.", body = SubmissionView))
)]
pub(crate) async fn check_submission(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, submission)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<SubmissionView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = find(&txn, project, submission)
        .await?
        .ok_or_else(not_found)?;
    txn.rollback().await?;
    let shown = Shown::new(&cx);
    let site = shown
        .playbook(&row.destination_id)
        .map(|playbook| playbook.url.clone());
    let readers = Readers::new(&cx, TenantScope::of(&caller), cx.call(&caller.workspace));
    let saved = readers.follow(row, site.as_deref()).await?;
    Ok(Json(shown.view(saved)))
}
