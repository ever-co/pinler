// SPDX-License-Identifier: Apache-2.0
//! Variants of a prompt: other wordings of the same question, grouped under it, written by a person or translated by the
//! project's writing model into other languages. A translation comes back as drafts; nothing is saved until a person
//! saves each draft as a variant.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::open;
use super::prompts::{
    PromptView, PromptsQuery, cap_of, chosen_language, keys_in, listed, market_of, project_markets,
    standing, writer,
};
use super::writing::{Purpose, ask_writer};
use crate::domain::language::found as found_language;
use crate::domain::prompts::{self, Skip, names_brand};
use crate::domain::translate::{MOST_LANGUAGES, read, request};
use crate::labelling::after_save;
use crate::store::prompts::{NewPrompt, brand_names, prompts_of, tags_of};
use crate::tables::kinds::{CallKind, PromptSource, SetBy};

const NO_SUCH_PROMPT: &str = "This project has no such prompt.";
const LANGUAGES: &str = "Choose 1 to 10 languages other than the language of the prompt.";
const NO_TRANSLATION: &str =
    "The model answered without a translation. Translate again, or choose another writing model.";

/// Another wording of a prompt.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct VariantInput {
    /// At most 300 characters.
    pub(crate) text: String,
    /// The language it is written in, such as `de`. Without it, it is found from the words.
    #[serde(default)]
    pub(crate) language: Option<String>,
    /// Two letters, such as `DE`: a market of the project to ask it from. Without it, the market of its language, else
    /// the market of its prompt.
    #[serde(default)]
    pub(crate) country: Option<String>,
    /// Whether it is a translation a person read and saved.
    #[serde(default)]
    pub(crate) translated: bool,
}

/// The languages to translate a prompt into.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct TranslationInput {
    /// 1 to 10 codes such as `de` or `pt-BR`, other than the language of the prompt.
    pub(crate) languages: Vec<String>,
}

/// One translation the model wrote, not saved.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslationDraft {
    pub(crate) language: String,
    pub(crate) text: String,
}

/// The drafts of a translation, in the order of the languages asked. A language the model gave no usable text for is
/// left out.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TranslationsView {
    pub(crate) drafts: Vec<TranslationDraft>,
}

pub(crate) fn add_variant_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("add_visibility_variant"))
        .undone_by(
            Undo::by(ToolName::from_static("update_visibility_prompt"))
                .answer("promptId", "id")
                .fixed("enabled", false),
        )
        .changes(super::shown::prompt("Asks this question in one more way."))
        .no_outside_text()
        .description("Add another wording of a prompt as a variant in its group, with the same persona and tags. Its language is found from its words unless given, and it is asked from the market of that language unless a country is given. Counts under the plan's number of prompts.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
        .rename(Member::path("promptId"), "promptId")
}

pub(crate) fn translate_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("translate_visibility_prompt"))
        .changes(super::shown::prompt("Translates this question."))
        .description("Translate a prompt into up to 10 other languages with the project's writing model. Answers drafts and saves nothing; save each draft as a variant. Counts against a daily cap.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
        .rename(Member::path("promptId"), "promptId")
}

/// Add a variant to a prompt
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/visibility/prompts/{promptId}/variants",
    operation_id = "addVisibilityVariant",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("promptId" = Uuid, Path, description = "The prompt, or a variant of it: a variant goes into the group of its prompt.")
    ),
    request_body = VariantInput,
    responses(
        (status = 201, description = "The variant as saved.", body = PromptView),
        (status = 404, description = "The project has no such prompt."),
        (status = 409, description = "The project has this prompt already, or asks as many as its plan allows.")
    )
)]
pub(crate) async fn add_visibility_variant(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, prompt_id)): Path<(Uuid, Uuid)>,
    Body(input): Body<VariantInput>,
) -> ApiResult<(StatusCode, Json<PromptView>)> {
    let (text, key) = prompts::written(&input.text)?;
    let cap = cap_of(&cx, &caller).await?;
    let opened = open(&cx, &caller, id).await?;
    let rows = prompts_of(&opened.txn, opened.project).await?;
    let asked = rows.iter().find(|row| row.id == prompt_id);
    let asked = asked.ok_or_else(|| Problem::not_found(NO_SUCH_PROMPT))?;
    let top_id = asked.parent_id.unwrap_or(asked.id);
    let top = rows.iter().find(|row| row.id == top_id);
    let top = top.ok_or_else(|| Problem::not_found(NO_SUCH_PROMPT))?;
    let markets = project_markets(&opened).await?;
    let languages: Vec<&str> = markets.iter().map(|one| one.language.as_str()).collect();
    let own = markets.iter().find(|one| one.country == top.country);
    let own = own.map_or(top.language.as_str(), |one| one.language.as_str());
    let (language, language_set_by) = match input.language.as_deref() {
        Some(written) => (chosen_language(written)?, SetBy::Person),
        None => (found_language(&text, &languages, own), SetBy::WorkedOut),
    };
    let spoken = markets.iter().find(|one| one.language == language);
    let mut country = spoken.map_or_else(|| top.country.clone(), |one| one.country.clone());
    if let Some(written) = input.country.as_deref() {
        country = market_of(&opened, Some(written)).await?.0;
    }
    if keys_in(&rows, &country).contains(&key) {
        return Err(prompts::already_saved().into());
    }
    if prompts::room(&standing(&rows), cap) == 0 {
        return Err(Problem::conflict("over_cap", Skip::OverCap.sentence(cap)).into());
    }
    let mut tags = tags_of(&opened.txn, opened.project).await?;
    let names = brand_names(&opened.txn, opened.project).await?;
    let source = if input.translated {
        PromptSource::Translated
    } else {
        PromptSource::Person
    };
    let new = NewPrompt {
        branded: names_brand(&text, &names),
        text,
        key,
        country,
        language,
        language_set_by,
        persona: top.persona_id,
        tags: tags.remove(&top.id).unwrap_or_default(),
        parent: Some(top.id),
        source,
    };
    let added = writer(&cx, &opened).add_prompts(vec![new]).await?;
    cx.jobs()
        .add(&opened.txn, after_save(opened.project, cx.now()))
        .await?;
    let mut list = listed(&opened, cap, &PromptsQuery::default()).await?;
    opened.txn.commit().await?;
    let saved = list.prompts.iter().position(|one| added.contains(&one.id));
    let saved = saved
        .map(|at| list.prompts.swap_remove(at))
        .ok_or_else(Problem::internal)?;
    Ok((StatusCode::CREATED, Json(saved)))
}

/// The languages asked, each once and as kept, or the refusal that says which may be asked.
fn languages_asked(written: &[String], own: &str) -> Result<Vec<String>, Problem> {
    let wrong = || Problem::new(422, "invalid_languages", LANGUAGES);
    let mut languages: Vec<String> = Vec::new();
    for one in written {
        let language = chosen_language(one)?;
        if language != own && !languages.contains(&language) {
            languages.push(language);
        }
    }
    if languages.is_empty() || languages.len() > MOST_LANGUAGES {
        return Err(wrong());
    }
    Ok(languages)
}

/// Translate a prompt into other languages
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/visibility/prompts/{promptId}/translations",
    operation_id = "translateVisibilityPrompt",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("promptId" = Uuid, Path, description = "The prompt.")
    ),
    request_body = TranslationInput,
    responses(
        (status = 200, description = "The drafts, saved nowhere.", body = TranslationsView),
        (status = 404, description = "The project has no such prompt."),
        (status = 409, description = "The project has no writing model yet."),
        (status = 429, description = "The daily cap of translations is reached; `opensAt` says when it opens again."),
        (status = 502, description = "The model refused, failed or answered without a translation.")
    )
)]
pub(crate) async fn translate_visibility_prompt(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, prompt_id)): Path<(Uuid, Uuid)>,
    Body(input): Body<TranslationInput>,
) -> ApiResult<Json<TranslationsView>> {
    let opened = open(&cx, &caller, id).await?;
    let rows = prompts_of(&opened.txn, opened.project).await?;
    let found = rows.iter().find(|row| row.id == prompt_id);
    let found = found.ok_or_else(|| Problem::not_found(NO_SUCH_PROMPT))?;
    let languages = languages_asked(&input.languages, &found.language)?;
    let (text, from) = (found.text.clone(), found.language.clone());
    let purpose = Purpose {
        kind: CallKind::Translate,
        cap_name: "prompt translations",
    };
    let question = |model: Option<&str>| request(&text, &from, &languages, model);
    let reply = ask_writer(&cx, &caller, opened, purpose, question).await?;
    let drafts = read(&reply.text, &languages);
    if drafts.is_empty() {
        return Err(Problem::new(502, "no_translation", NO_TRANSLATION).into());
    }
    let drafts = drafts.into_iter().map(|draft| TranslationDraft {
        language: draft.language,
        text: draft.text,
    });
    Ok(Json(TranslationsView {
        drafts: drafts.collect(),
    }))
}
