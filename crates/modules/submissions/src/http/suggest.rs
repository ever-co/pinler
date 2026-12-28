// SPDX-License-Identifier: Apache-2.0
//! The summary a writing model the workspace connected proposes for a draft. Nothing is saved: the person keeps it
//! with a change of the draft.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::{PartId, ToolName};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiError, ApiResult, Body, Path};
use ever_pinler_model_api::{ModelChat, ModelClient};
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_submissions_api::no_profile;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::entries::{Shown, not_found};
use super::{Opened, open};
use crate::build::entry_profile;
use crate::entries::find;
use crate::profiles;
use crate::suggest::{self, Suggestion};

/// What the demo says instead of asking a model.
pub(crate) const NOT_IN_DEMO: &str =
    "The demo does not write with AI. Open your own workspace to use a connected writer.";
const NO_WRITER: &str = "Writing model was not found.";

pub(crate) fn suggest_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("suggest_submission_summary"))
        .changes(super::shown::entry("Lets a model write a summary for this entry."))
        .description("Ask a writing model the workspace connected (list_content_writers) for a summary that fits the length limit and checklist of this destination, written from the product profile only. It spends tokens on the workspace account, so ask the person first. Nothing is saved: show the summary to the person, then keep it with update_submission_draft using the returned entry. Refused where the destination forbids generated text.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
}

/// The writing model to ask.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = SubmissionSummaryInput)]
pub(crate) struct SummaryInput {
    /// The id of a writing model the workspace connected.
    #[schema(pattern = "^[a-z][a-z0-9-]{1,63}$")]
    writer_id: String,
}

/// The written summary, not saved.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SubmissionSummarySuggestion)]
pub(crate) struct SuggestionView {
    /// The writing model that was asked.
    writer_id: String,
    /// The summary the model wrote.
    summary: String,
    /// The draft entry that carries it: the whole line for a Markdown list.
    entry: String,
    /// The longest summary the destination takes.
    max_length: u32,
    /// The model that answered.
    #[schema(required = true)]
    model: Option<String>,
    /// The tokens of the question, where the service says.
    #[schema(required = true)]
    input_tokens: Option<u64>,
    /// The tokens of the answer, where the service says.
    #[schema(required = true)]
    output_tokens: Option<u64>,
}

impl SuggestionView {
    fn of(writer_id: String, suggestion: Suggestion) -> Self {
        Self {
            writer_id,
            summary: suggestion.summary,
            entry: suggestion.entry,
            max_length: u32::try_from(suggestion.max_length).unwrap_or(u32::MAX),
            model: suggestion.model,
            input_tokens: suggestion.input_tokens,
            output_tokens: suggestion.output_tokens,
        }
    }
}

/// Ask the workspace's writing model for a summary that fits the destination
///
/// The model the workspace connected with its own key writes a summary from the product profile, within the
/// destination's length limit and following its checklist. Nothing is saved: keep it through updateSubmissionDraft with
/// the returned entry, which is the whole line for a Markdown list. Refused when the destination forbids generated text
/// and once the entry was sent.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/submissions/{submissionId}/summary-suggestion",
    operation_id = "suggestSubmissionSummary",
    tag = "Submissions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("submissionId" = Uuid, Path, description = "The submission."),
    ),
    request_body = SummaryInput,
    responses((status = 200, description = "The written summary, not saved.", body = SuggestionView))
)]
pub(crate) async fn suggest_submission_summary(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, submission)): Path<(Uuid, Uuid)>,
    Body(input): Body<SummaryInput>,
) -> ApiResult<Json<SuggestionView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    let row = find(&txn, project, submission).await?;
    let row = row.ok_or_else(not_found)?;
    let shown = Shown::new(&cx);
    let playbook = suggest::may_suggest(row.state, shown.playbook(&row.destination_id))?;
    let profile = profiles::find(&txn, project).await?;
    txn.rollback().await?;
    let profile = profile.ok_or_else(no_profile)?;
    let client = writer(&cx, &caller, &input.writer_id).await?;
    let max_length = suggest::max_length(playbook);
    let asked = suggest::request(playbook, &profile, max_length);
    let mut call = cx.call(&caller.workspace);
    call.deadline = cx.now() + suggest::ANSWER_WAIT;
    let answer = client.complete(&call, asked).await;
    let written = suggest::written(
        answer,
        playbook,
        &entry_profile(&profile),
        row.section.as_deref(),
        max_length,
    )?;
    Ok(Json(SuggestionView::of(input.writer_id, written)))
}

/// The writing model of the workspace, with the old sentences when it is not there or not connected.
async fn writer(cx: &ModuleContext, caller: &Principal, id: &str) -> ApiResult<ModelClient> {
    let no_writer = || Problem::not_found(NO_WRITER);
    let part = PartId::parse(id).map_err(|_| no_writer())?;
    let scope = TenantScope::of(caller);
    let model = match cx.connected::<dyn ModelChat>(&scope, &part).await {
        Ok(model) => model,
        Err(Unavailable::NotConnected) => {
            return Err(not_connected(cx, &scope, &part).await.into());
        }
        Err(Unavailable::NotInstalled | Unavailable::SwitchedOff) => return Err(no_writer().into()),
        Err(Unavailable::Failed(why)) => return Err(ApiError::internal(why)),
    };
    ModelClient::new(Ok(model)).map_err(|_| no_writer().into())
}

/// The old sentence names the model the person should connect.
async fn not_connected(cx: &ModuleContext, scope: &TenantScope, part: &PartId) -> Problem {
    let states = cx.plugins::<dyn ModelChat>(scope).await.unwrap_or_default();
    let named = states.into_iter().find(|state| &state.manifest.id == part);
    let sentence = named.map_or_else(
        || ever_pinler_model_api::NOT_CONNECTED.to_owned(),
        |state| format!("Connect {} with an API key first.", state.manifest.title),
    );
    Problem::conflict("writer_not_connected", sentence)
}
