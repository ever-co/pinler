// SPDX-License-Identifier: Apache-2.0
//! Headlines from the finished keyword research of a project.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiError, ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_data_api::{CompletedRunsAsked, ResearchData, Run, RunOrder};
use uuid::Uuid;

use super::{Opened, open};
use crate::headlines::{gate, insert, planned_keys};
use crate::suggestions::{KEYWORD_RESEARCH, ranked, suggest};
use crate::tables::kinds::HeadlineState;
use crate::views::{HeadlineView, SuggestInput, SuggestedSummary, SuggestedView};

/// How many finished runs are read, the newest first.
const RUNS_READ: u32 = 100;
/// How many headlines one request adds when it does not say.
const USUAL: usize = 10;

pub(super) fn suggest_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("suggest_content_headlines"))
        .description("Suggest headlines from the latest completed keyword and keyword gap research, best opportunity first. A query already planned, written or declined is never suggested again. With autopilot on they go straight to the queue; otherwise show them to the person to schedule or decline.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .differs("limit", "The default stands in the schema now; without it an agent gets 10 suggestions as before.")
}

/// Suggest headlines from the project's keyword research
///
/// Reads the latest completed keyword and keyword gap research, ranks each query by monthly searches against difficulty,
/// and stores the best ones as suggested headlines, or as scheduled ones when autopilot is on. A query already planned,
/// written or declined is never suggested again, and the settings' avoided topics and excluded competitors apply. Without
/// completed keyword research the request is refused.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/content/suggestions",
    operation_id = "suggestContentHeadlines",
    tag = "Content",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = SuggestInput,
    responses((status = 200, description = "Successful response.", body = SuggestedView))
)]
pub(super) async fn suggest_content_headlines(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<SuggestInput>,
) -> ApiResult<Json<SuggestedView>> {
    let Opened { txn, project } = open(&cx, &caller, id).await?;
    txn.rollback().await?;
    // The research is read before the transaction of the plan, which stays short.
    let runs = keyword_research(&cx, &caller, project.id).await?;
    if runs.is_empty() {
        return Err(no_research().into());
    }
    let txn = cx.txn(&TenantScope::of(&caller)).await?;
    let (settings, mut gate) = gate(&txn, project.id, None).await?;
    let used = planned_keys(&txn, project.id).await?;
    let ranked = ranked(&runs, &used);
    let available = ranked.len();
    let choices = settings.choices;
    let language = choices.language.as_deref().unwrap_or(&project.language);
    let state = if choices.autopilot {
        HeadlineState::Scheduled
    } else {
        HeadlineState::Suggested
    };
    let wanted = input.limit.unwrap_or(USUAL);
    let suggested = suggest(ranked, &mut gate, language, state, wanted);
    let asked = suggested.headlines.len();
    let kept = insert(&txn, project.id, suggested.headlines, cx.ids(), cx.now()).await?;
    txn.commit().await?;
    let inserted = kept.into_iter().flatten().map(HeadlineView::from);
    let inserted: Vec<HeadlineView> = inserted.collect();
    // Another request stored the rest meanwhile.
    let raced = asked.saturating_sub(inserted.len());
    let summary = SuggestedSummary {
        inserted: inserted.len(),
        available,
        refused: suggested.refused + raced,
        runs: runs.len(),
    };
    Ok(Json(SuggestedView { inserted, summary }))
}

/// The newest finished keyword research of the project.
async fn keyword_research(
    cx: &ModuleContext,
    caller: &Principal,
    project: ProjectId,
) -> ApiResult<Vec<Run>> {
    let scope = TenantScope::of(caller);
    let research = cx.service::<dyn ResearchData>(&scope).await;
    let research = research.map_err(|why| ApiError::from(unread_research()).log(why))?;
    let asked = CompletedRunsAsked {
        project,
        capabilities: KEYWORD_RESEARCH.map(str::to_owned).to_vec(),
        order: RunOrder::Completion,
        limit: RUNS_READ,
    };
    let call = cx.call(&caller.workspace);
    let found = research.completed_runs(&call, asked).await;
    let found = found.map_err(|why| {
        let log = format!("{}: {}", why.code, why.log);
        ApiError::from(unread_research()).log(log)
    })?;
    Ok(found?)
}

fn no_research() -> Problem {
    Problem::conflict(
        "no_keyword_research",
        "Run keyword research or a keyword gap first. Suggestions come from its results.",
    )
}

/// The module of research is off or does not answer. That says nothing about what it holds.
fn unread_research() -> Problem {
    Problem::unavailable(
        "research_unread",
        "The keyword research of this project could not be read, so nothing was suggested. Try again later.",
    )
}
