// SPDX-License-Identifier: Apache-2.0
//! The buyer questions of a project: read with the routes that ask them, saved whole, and suggested.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_host_rules::competitor::{competitor_host, unique_competitors};
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_research_api::{QuestionsAsked, Research};
use ever_pinler_research_data_api::{CompletedRunsAsked, ResearchData, Run, RunOrder};
use ever_pinler_text_rules::limits::buyer_questions::DEFAULT_SUGGESTIONS;
use serde::Deserialize;
use serde_json::json;
use utoipa::ToSchema;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::{Array, ArrayBuilder, ObjectBuilder, Type};
use uuid::Uuid;

use super::views::{
    QuestionView, QuestionsView, RouteView, SavedQuestionsView, SourcesView, SuggestionView,
    SuggestionsView,
};
use super::{Opened, open};
use crate::domain::product::Product;
use crate::domain::questions::{
    KEYWORD_OPERATIONS, KeywordIdea, Known, keyword_ideas, suggest_questions, unique_questions,
};
use crate::neighbours::{beside, profile};
use crate::questions::{Kept, Saved, find, save};
use crate::tables::question_set;

/// How many runs of keyword research suggestions are made from.
const KEYWORD_RUNS: u32 = 100;

const CHANGED_SINCE_OPENED: &str =
    "The buyer questions changed since you opened them. Open them again, then save.";
const NO_SITE: &str = "Give each competitor as its site, such as acme.com.";
const NOTHING_TO_GO_ON: &str = "Run keyword research, fill in the product profile or name competitors first. Suggestions come from them.";
const ROUTES_UNREAD: &str = "Research is not available in this workspace, so the answer routes that ask these questions could not be read.";
const KEYWORDS_UNREAD: &str =
    "Research is not available in this workspace, so its keyword research could not be read.";
const STILL_ASKED: &str = "Research is switched off here, so the schedules of the questions you removed cannot be paused. An owner can switch it on in Settings, then save again.";
const TOO_MANY_QUESTIONS: &str = "Keep at most 50 buyer questions.";
const QUESTION_LENGTH_SAID: &str = "Keep each question between 1 and 300 characters.";
const TOO_MANY_COMPETITORS: &str = "Name at most 10 competitors.";
const SUGGESTED: &str =
    "The default stands in the schema now; without it an agent gets as many suggestions as before.";
/// Why the schema of a tool names a larger number than the old one did, or none.
pub(super) const WIDER: &str =
    "A revision is a 32-bit number, which the schema now states with its maximum.";

pub(crate) fn conflict(sentence: impl Into<String>) -> Problem {
    Problem::conflict("buyer_questions_conflict", sentence)
}

pub(crate) fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_buyer_questions"))
        .description("Read the buyer questions: what a buyer would ask an answer engine without naming the product, the competitors the answers are read against, and the answer routes that already ask each question on a schedule.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn save_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(true).idempotent(true);
    ToolNote::new(ToolName::from_static("save_buyer_questions"))
        .description("Save the whole list of buyer questions (up to 50, 300 characters each) and competitors (up to 10 sites such as acme.com). Write questions as a buyer would ask them, without the product name. Send the revision get_buyer_questions returned, 0 before the first save. Removing a question pauses the schedules that ask it; paused says how many.")
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
        .differs("revision", WIDER)
}

pub(crate) fn suggest_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("suggest_buyer_questions"))
        .description("Suggest buyer questions from the project's keyword research, the product profile's categories and the saved competitors. Nothing is saved: keep the ones worth asking with save_buyer_questions, or write better ones yourself.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
        .differs("limit", SUGGESTED)
}

/// The whole list as it should be kept.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = BuyerQuestionsInput)]
pub(crate) struct QuestionsInput {
    /// The revision that was read.
    #[schema(minimum = 0)]
    revision: i32,
    #[schema(schema_with = questions_asked)]
    questions: Vec<String>,
    /// Sites such as acme.com; an address keeps only its host.
    #[schema(schema_with = competitors_asked)]
    competitors: Vec<String>,
}

/// A list of texts with the sentence for a list that is too long, and the one for a text of another length.
fn texts(most: usize, longest: usize, too_many: &str, wrong_length: Option<&str>) -> Array {
    let said = |sentence: &str| Extensions::from_iter([("x-message", json!(sentence))]);
    let text = ObjectBuilder::new()
        .schema_type(Type::String)
        .min_length(Some(1))
        .max_length(Some(longest))
        .extensions(wrong_length.map(said));
    ArrayBuilder::new()
        .items(text)
        .max_items(Some(most))
        .extensions(Some(Extensions::from_iter([(
            "x-too-many",
            json!(too_many),
        )])))
        .build()
}

fn questions_asked() -> Array {
    texts(50, 300, TOO_MANY_QUESTIONS, Some(QUESTION_LENGTH_SAID))
}

fn competitors_asked() -> Array {
    texts(10, 253, TOO_MANY_COMPETITORS, None)
}

/// How many suggestions.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = SuggestBuyerQuestionsInput)]
pub(crate) struct SuggestInput {
    #[schema(nullable = false, minimum = 1, maximum = 50, default = 15)]
    limit: Option<u32>,
}

/// The answer routes that ask the questions of a list already, by question.
#[derive(Default)]
struct Routes {
    by_question: HashMap<String, Vec<RouteView>>,
    problem: Option<&'static str>,
}

/// The list as people see it, each question with the routes that ask it.
fn view(row: question_set::Model, mut routes: Routes) -> QuestionsView {
    let questions = row.questions.into_iter().map(|question| QuestionView {
        routes: routes.by_question.remove(&question).unwrap_or_default(),
        question,
    });
    QuestionsView {
        revision: row.revision,
        competitors: row.competitors,
        questions: questions.collect(),
        updated_at: Some(row.updated_at),
        routes_problem: routes.problem,
    }
}

/// Before the first save.
const fn nothing_saved() -> QuestionsView {
    QuestionsView {
        revision: 0,
        competitors: Vec::new(),
        questions: Vec::new(),
        updated_at: None,
        routes_problem: None,
    }
}

async fn routes(cx: &ModuleContext, opened: &Opened, questions: &[String]) -> ApiResult<Routes> {
    if questions.is_empty() {
        return Ok(Routes::default());
    }
    let Ok(research) = beside::<dyn Research>(cx, &opened.scope).await? else {
        return Ok(Routes {
            problem: Some(ROUTES_UNREAD),
            ..Routes::default()
        });
    };
    let asked = QuestionsAsked {
        project: opened.id,
        questions: questions.to_vec(),
    };
    let found = research.question_routes(&opened.call, asked).await??;
    let by_question = found.into_iter().map(|one| {
        let routes = one.routes.into_iter().map(RouteView::from).collect();
        (one.question, routes)
    });
    Ok(Routes {
        by_question: by_question.collect(),
        problem: None,
    })
}

/// Read the buyer questions
///
/// The questions a buyer would ask an answer engine without naming the product, the competitors their answers are read
/// against, and the answer routes that already ask each question on a schedule. Without the research module no question
/// shows its routes, and `routesProblem` says so.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/buyer-questions",
    operation_id = "getBuyerQuestions",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "Successful response.", body = QuestionsView))
)]
pub(crate) async fn get_buyer_questions(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<QuestionsView>> {
    let opened = open(&cx, &caller, id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let row = find(&txn, opened.id).await?;
    txn.rollback().await?;
    let Some(row) = row else {
        return Ok(Json(nothing_saved()));
    };
    let routes = routes(&cx, &opened, &row.questions).await?;
    Ok(Json(view(row, routes)))
}

/// Save the buyer questions
///
/// Saves the whole list. Questions that differ only in case, punctuation or a year are kept once, and each competitor is
/// kept as its site's host. The revision sent must be the current one, 0 before the first save. The schedules that ask a
/// removed question are paused, never deleted, and can be resumed. While research is switched off they cannot be paused, so
/// a list that leaves out a saved question is refused.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/buyer-questions",
    operation_id = "saveBuyerQuestions",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = QuestionsInput,
    responses((status = 200, description = "Successful response.", body = SavedQuestionsView))
)]
pub(crate) async fn save_buyer_questions(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<QuestionsInput>,
) -> ApiResult<Json<SavedQuestionsView>> {
    let opened = open(&cx, &caller, id).await?;
    let names_no_site = |text: &String| competitor_host(text).is_none();
    if input.competitors.iter().any(names_no_site) {
        return Err(Problem::bad_request(NO_SITE).into());
    }
    let kept = Kept {
        questions: unique_questions(&input.questions),
        competitors: unique_competitors(&input.competitors),
    };
    // A list that is saved is answered, so what the answer needs is read first.
    let routes = routes(&cx, &opened, &kept.questions).await?;
    let txn = cx.txn(&opened.scope).await?;
    let saved = save(&txn, opened.id, input.revision, kept, cx.now()).await?;
    let (row, removed) = match saved {
        Saved::Stale => return Err(conflict(CHANGED_SINCE_OPENED).into()),
        Saved::Same(row) => (row, Vec::new()),
        Saved::Changed { row, removed } => (row, removed),
    };
    let paused = pause(&cx, &opened, &txn, removed).await?;
    txn.commit().await?;
    let saved = view(row, routes);
    Ok(Json(SavedQuestionsView { saved, paused }))
}

/// A question taken off the list stops costing runs: the schedules that ask it are paused in the same transaction. The
/// schedules of a module that is switched off only wait, and would ask it again later. Where research is not installed
/// there are none.
async fn pause(
    cx: &ModuleContext,
    opened: &Opened,
    txn: &ever_pinler_db::TenantTxn,
    removed: Vec<String>,
) -> ApiResult<u64> {
    if removed.is_empty() {
        return Ok(0);
    }
    let research = match beside::<dyn Research>(cx, &opened.scope).await? {
        Ok(research) => research,
        Err(Unavailable::NotInstalled) => return Ok(0),
        Err(_) => return Err(Problem::conflict("research_off", STILL_ASKED).into()),
    };
    let asked = QuestionsAsked {
        project: opened.id,
        questions: removed,
    };
    Ok(research.pause(&opened.call, txn, asked).await??)
}

/// The keywords the project's research found, and in how many runs.
async fn keywords(
    research: &dyn ResearchData,
    opened: &Opened,
) -> ApiResult<(Vec<KeywordIdea>, usize)> {
    let asked = CompletedRunsAsked {
        project: opened.id,
        capabilities: KEYWORD_OPERATIONS.map(str::to_owned).to_vec(),
        order: RunOrder::Completion,
        limit: KEYWORD_RUNS,
    };
    let runs: Vec<Run> = research.completed_runs(&opened.call, asked).await??;
    let ids: Vec<String> = runs.iter().map(|run| run.id.uuid().to_string()).collect();
    let findings = runs.iter().zip(&ids).flat_map(|(run, id)| {
        let findings = run.observations.iter();
        findings.map(move |finding| (id.as_str(), finding))
    });
    Ok((keyword_ideas(findings), runs.len()))
}

/// Suggest buyer questions
///
/// Suggests questions from the project's keyword research, the product profile's categories and the saved competitors. No
/// suggestion names the product, and none repeats a saved question. Without the research module the suggestions come from
/// the rest, and `sources.keywordsProblem` says so. Nothing is saved.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/buyer-questions/suggestions",
    operation_id = "suggestBuyerQuestions",
    tag = "Mentions",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = SuggestInput,
    responses((status = 200, description = "Successful response.", body = SuggestionsView))
)]
pub(crate) async fn suggest_buyer_questions(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<SuggestInput>,
) -> ApiResult<Json<SuggestionsView>> {
    let opened = open(&cx, &caller, id).await?;
    let profile = profile(&cx, &opened.scope, &opened.call, opened.id).await?;
    let txn = cx.txn(&opened.scope).await?;
    let row = find(&txn, opened.id).await?;
    txn.rollback().await?;
    let research = beside::<dyn ResearchData>(&cx, &opened.scope).await?;
    let (keywords, keyword_runs) = match &research {
        Ok(research) => keywords(research.as_ref(), &opened).await?,
        Err(_) => (Vec::new(), 0),
    };
    let (saved, competitors) = row.map_or_default(|row| (row.questions, row.competitors));
    let brand_terms = Product::of(&opened.project, profile.as_ref()).brand_terms();
    let kind = profile.as_ref().map(|profile| profile.kind.as_str());
    let kind = kind.map(str::to_owned);
    let categories = profile.map_or_default(|profile| profile.categories);
    if keywords.is_empty() && categories.is_empty() && competitors.is_empty() {
        // Without its research nobody knows whether the project has keywords.
        research?;
        return Err(conflict(NOTHING_TO_GO_ON).into());
    }
    let sources = SourcesView {
        keyword_runs,
        categories: categories.len(),
        competitors: competitors.len(),
        keywords_problem: research.is_err().then_some(KEYWORDS_UNREAD),
    };
    let limit = input.limit.and_then(|limit| usize::try_from(limit).ok());
    let known = Known {
        keywords,
        categories,
        kind,
        competitors,
        brand_terms,
        saved,
        language: opened.project.language,
        limit: limit.unwrap_or(DEFAULT_SUGGESTIONS),
    };
    let suggestions = suggest_questions(&known).into_iter();
    Ok(Json(SuggestionsView {
        suggestions: suggestions.map(SuggestionView::from).collect(),
        sources,
    }))
}
