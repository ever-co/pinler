// SPDX-License-Identifier: Apache-2.0
//! Suggestions of new prompts: five at a time from one source, written by the project's writing model in the language of
//! a market, without a near repeat of a saved prompt. Nothing is saved; a person adds the ones they keep.

use std::collections::HashSet;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::prompts::market_of;
use super::writing::{Purpose, ask_writer};
use super::{Opened, open};
use crate::domain::prompts::names_brand;
use crate::domain::suggest::{Source, Subject, near_key, read, request, seeds};
use crate::store::companies::{brand_row, companies_of};
use crate::store::personas::personas_of;
use crate::store::prompts::{brand_names, prompts_of};
use crate::tables::kinds::{CallKind, CompanyKind};
use crate::tables::setup::persona;

const NO_SUCH_SOURCE: &str =
    "Choose where to start: site, keywords, questions, competitors or personas.";
const NO_COMPETITORS: &str = "Add a competitor first.";
const NO_PERSONAS: &str = "Add a persona first.";
const NO_SUCH_PERSONA: &str = "This project has no such persona.";
const NOTHING_NEW: &str =
    "The model suggested nothing new this time. Suggest again, or start from another source.";

/// Where to start, and for which market.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SuggestionInput {
    /// `site`, `keywords`, `questions` (searches from the site's search console), `competitors` or `personas`.
    pub(crate) from: String,
    /// Two letters, such as `DE`: the market the suggestions are written for. Without it, the default market.
    #[serde(default)]
    pub(crate) country: Option<String>,
    /// For `personas`: one persona of the project. Without it, every persona.
    #[serde(default)]
    pub(crate) persona_id: Option<Uuid>,
    /// For `keywords` and `questions`: one a line, at most 200 lines of at most 200 characters.
    #[serde(default)]
    pub(crate) lines: Option<String>,
}

/// One suggestion, not saved.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SuggestionView {
    pub(crate) text: String,
    /// Whether it names the brand.
    pub(crate) branded: bool,
}

/// Up to five suggestions for one market.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SuggestionsView {
    pub(crate) from: String,
    /// The market they are written for.
    pub(crate) country: String,
    pub(crate) language: String,
    pub(crate) suggestions: Vec<SuggestionView>,
}

pub(crate) fn suggest_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("suggest_visibility_prompts"))
        .changes(super::shown::asked_as("Suggests questions."))
        .description("Suggest five new prompts with the project's writing model, from the site, a keyword list, search console questions, the competitors or the personas, in the language of a market. None repeats a saved prompt; nothing is saved. Counts against a daily cap.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
}

/// The brand the suggestions are about, as set-up research saved it, else as the project names it.
async fn subject_of(opened: &Opened, country: String, language: String) -> ApiResult<Subject> {
    let brand = brand_row(&opened.txn, opened.project).await?;
    let subject = match brand {
        Some(brand) => Subject {
            name: brand.name,
            host: brand.host,
            path: brand.scope_path,
            description: brand.description,
            country,
            language,
        },
        None => Subject {
            name: opened.site.name.clone(),
            host: opened.site.domain.clone(),
            path: None,
            description: None,
            country,
            language,
        },
    };
    Ok(subject)
}

/// A persona in one line, its empty parts left out.
fn persona_line(persona: persona::Model) -> String {
    let parts = [persona.role, persona.need, persona.budget, persona.place];
    let known: Vec<String> = parts.into_iter().flatten().collect();
    if known.is_empty() {
        return persona.name;
    }
    format!("{}: {}", persona.name, known.join("; "))
}

/// What the model starts from, read from the request or from what the project saved.
async fn seeds_of(
    opened: &Opened,
    source: Source,
    input: &SuggestionInput,
) -> ApiResult<Vec<String>> {
    let lines = match source {
        Source::Site => Vec::new(),
        Source::Keywords | Source::Questions => {
            seeds(input.lines.as_deref().unwrap_or_default(), source)?
        }
        Source::Competitors => {
            let competitors =
                companies_of(&opened.txn, opened.project, CompanyKind::Competitor).await?;
            let names: Vec<String> = competitors
                .into_iter()
                .map(|one| one.company.name)
                .collect();
            if names.is_empty() {
                return Err(Problem::new(422, "no_competitors", NO_COMPETITORS).into());
            }
            names
        }
        Source::Personas => {
            let mut personas = personas_of(&opened.txn, opened.project).await?;
            if let Some(wanted) = input.persona_id {
                personas.retain(|persona| persona.id == wanted);
                if personas.is_empty() {
                    return Err(Problem::new(422, "unknown_persona", NO_SUCH_PERSONA).into());
                }
            }
            if personas.is_empty() {
                return Err(Problem::new(422, "no_personas", NO_PERSONAS).into());
            }
            personas.into_iter().map(persona_line).collect()
        }
    };
    Ok(lines)
}

/// Suggest new prompts
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/visibility/prompts/suggestions",
    operation_id = "suggestVisibilityPrompts",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = SuggestionInput,
    responses(
        (status = 200, description = "Up to five suggestions, saved nowhere.", body = SuggestionsView),
        (status = 409, description = "The project has no writing model yet."),
        (status = 422, description = "The source is unknown, or has nothing to start from."),
        (status = 429, description = "The daily cap of suggestions is reached; `opensAt` says when it opens again."),
        (status = 502, description = "The model refused, failed or suggested nothing new.")
    )
)]
pub(crate) async fn suggest_visibility_prompts(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<SuggestionInput>,
) -> ApiResult<Json<SuggestionsView>> {
    let source = Source::parse(input.from.trim());
    let source = source.ok_or_else(|| Problem::new(422, "invalid_source", NO_SUCH_SOURCE))?;
    let opened = open(&cx, &caller, id).await?;
    let (country, language) = market_of(&opened, input.country.as_deref()).await?;
    let lines = seeds_of(&opened, source, &input).await?;
    let subject = subject_of(&opened, country.clone(), language.clone()).await?;
    let rows = prompts_of(&opened.txn, opened.project).await?;
    let saved: HashSet<String> = rows.iter().map(|row| near_key(&row.text)).collect();
    let known: Vec<String> = rows.iter().rev().map(|row| row.text.clone()).collect();
    let names = brand_names(&opened.txn, opened.project).await?;
    let purpose = Purpose {
        kind: CallKind::Suggest,
        cap_name: "prompt suggestions",
    };
    let question = |model: Option<&str>| {
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        request(&subject, source, &lines, &known, model)
    };
    let reply = ask_writer(&cx, &caller, opened, purpose, question).await?;
    let texts = read(&reply.text, &saved);
    if texts.is_empty() {
        return Err(Problem::new(502, "nothing_new", NOTHING_NEW).into());
    }
    let suggestions = texts.into_iter().map(|text| SuggestionView {
        branded: names_brand(&text, &names),
        text,
    });
    Ok(Json(SuggestionsView {
        from: source.key().to_owned(),
        country,
        language,
        suggestions: suggestions.collect(),
    }))
}
