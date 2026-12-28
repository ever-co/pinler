// SPDX-License-Identifier: Apache-2.0
//! The rough monthly volume of a prompt, with how it is worked out and the phrases it comes from, or why there is none.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_research_api::{NewestAsked, Observed, ProjectId, Research, Run};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::open;
use crate::domain::volume::{Band, Match, Phrase, band, matches};
use crate::store::answers::searches_of;
use crate::store::prompts::prompt_of;

/// The operation of keyword research whose findings give monthly searches.
const KEYWORDS: &str = "keywords";
/// The kind of finding that is a phrase with its monthly searches.
const KEYWORD: &str = "keyword";

const NO_SUCH_PROMPT: &str = "This project has no such prompt.";
const METHOD: &str = "A rough range, never a measure: from 5% of the monthly searches of the least searched matching \
                      phrase to 25% of the most searched one, as only some of the people who search a phrase ask an \
                      answer engine instead. A phrase of the newest keyword research matches when the prompt holds \
                      all its words, or when an answer engine made that search while answering the prompt.";
const RESEARCH_OFF: &str =
    "Keyword research is not on in this workspace, so there are no monthly searches to start from.";
const NO_RESEARCH: &str = "This project has no keyword research yet. Run it to see a rough range.";
const NO_MATCH: &str = "No phrase of the newest keyword research matches this prompt or the searches engines made for it.";

/// The monthly asks a prompt may get.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub(crate) struct RangeView {
    pub(crate) low: u64,
    pub(crate) high: u64,
}

/// The keyword research the phrases come from.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct KeywordRunView {
    pub(crate) id: Uuid,
    /// The research provider.
    pub(crate) provider: String,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub(crate) completed_at: Option<OffsetDateTime>,
}

/// A phrase the range comes from.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PhraseView {
    pub(crate) phrase: String,
    pub(crate) monthly_searches: u64,
    /// `prompt_words` when the prompt holds all its words, `engine_search` when an engine made this search for it.
    pub(crate) matched_by: String,
}

/// The rough volume of one prompt.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VolumeView {
    pub(crate) prompt_id: Uuid,
    /// Monthly asks, from low to high; empty when there is no data.
    pub(crate) range: Option<RangeView>,
    /// How a range is worked out.
    pub(crate) method: String,
    /// Why there is no range: `research_off`, `no_research` or `no_match`.
    pub(crate) reason: Option<String>,
    /// The same, as a person reads it.
    pub(crate) sentence: Option<String>,
    /// The keyword research read, when there is one.
    pub(crate) research: Option<KeywordRunView>,
    /// The matching phrases, the most searched first.
    pub(crate) phrases: Vec<PhraseView>,
}

pub(crate) fn volume_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_prompt_volume"))
        .description("Read the rough monthly volume of a prompt as a range, never one number, with how it is worked out and the keyword phrases it comes from, or why there is none.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
        .rename(Member::path("promptId"), "promptId")
}

/// The phrases of a run: its findings of kind `keyword` whose value is a whole number of searches.
fn phrases_of(run: &Run) -> Vec<Phrase> {
    let keywords = run.observations.iter().filter(|one| one.kind == KEYWORD);
    let counted = keywords.filter_map(|one| match &one.value {
        Some(Observed::Number(number)) => number.as_u64().map(|searches| Phrase {
            text: one.label.clone(),
            searches,
        }),
        _ => None,
    });
    counted.collect()
}

fn phrase_view(found: Match) -> PhraseView {
    PhraseView {
        phrase: found.phrase.text,
        monthly_searches: found.phrase.searches,
        matched_by: found.by.key().to_owned(),
    }
}

fn without_range(prompt_id: Uuid, reason: &str, sentence: &str) -> VolumeView {
    VolumeView {
        prompt_id,
        range: None,
        method: METHOD.to_owned(),
        reason: Some(reason.to_owned()),
        sentence: Some(sentence.to_owned()),
        research: None,
        phrases: Vec::new(),
    }
}

/// Read the rough volume of a prompt
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/prompts/{promptId}/volume",
    operation_id = "getPromptVolume",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("promptId" = Uuid, Path, description = "The prompt.")
    ),
    responses(
        (status = 200, description = "The range with its method and phrases, or why there is none.", body = VolumeView),
        (status = 404, description = "The project has no such prompt.")
    )
)]
pub(crate) async fn get_prompt_volume(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, prompt_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<VolumeView>> {
    let opened = open(&cx, &caller, id).await?;
    let prompt = prompt_of(&opened.txn, opened.project, prompt_id).await?;
    let prompt = prompt.ok_or_else(|| Problem::not_found(NO_SUCH_PROMPT))?;
    let searches = searches_of(&opened.txn, opened.project, prompt_id).await?;
    drop(opened);
    let Ok(research) = cx.service::<dyn Research>(&TenantScope::of(&caller)).await else {
        return Ok(Json(without_range(prompt_id, "research_off", RESEARCH_OFF)));
    };
    let asked = NewestAsked {
        project: ProjectId::from(id),
        capability: KEYWORDS.to_owned(),
    };
    let newest = research
        .newest(&cx.call(&caller.workspace), asked)
        .await??;
    let Some(run) = newest else {
        return Ok(Json(without_range(prompt_id, "no_research", NO_RESEARCH)));
    };
    let found = matches(&prompt.text, &searches, &phrases_of(&run));
    let research = KeywordRunView {
        id: run.id.uuid(),
        provider: run.provider.clone(),
        completed_at: run.completed_at,
    };
    let Some(Band { low, high }) = band(&found) else {
        let mut view = without_range(prompt_id, "no_match", NO_MATCH);
        view.research = Some(research);
        return Ok(Json(view));
    };
    Ok(Json(VolumeView {
        prompt_id,
        range: Some(RangeView { low, high }),
        method: METHOD.to_owned(),
        reason: None,
        sentence: None,
        research: Some(research),
        phrases: found.into_iter().map(phrase_view).collect(),
    }))
}
