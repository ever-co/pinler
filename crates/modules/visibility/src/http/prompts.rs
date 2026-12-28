// SPDX-License-Identifier: Apache-2.0
//! The prompts of a project: listed with whether each is asked, names the brand and its intent and stage, added one at a
//! time or pasted many at once with a report of the lines left out, and changed: text, on or off, persona, tags, and
//! branded, intent or stage by hand. A save leaves new prompts to the model to label their intent and stage.

use std::collections::{BTreeMap, HashSet};

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Body, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::markets::{MarketView, markets_or_own};
use super::{Opened, open};
use crate::domain::labels::{Intent, Stage};
use crate::domain::language::found as found_language;
use crate::domain::markets::language as language_code;
use crate::domain::prompts::{self, Skip, Standing, names_brand};
use crate::labelling::after_save;
use crate::settings::PromptCap;
use crate::store::engines::{Writer, markets_of};
use crate::store::prompts::{
    BrandedChange, LabelChange, LanguageChange, NewPrompt, ParentChange, PersonaChange,
    PromptChange, brand_names, has_persona, prompts_of, tags_of,
};
use crate::tables::kinds::{PromptSource, SetBy};
use crate::tables::setup::prompt;

const NO_SUCH_PROMPT: &str = "This project has no such prompt.";
const NO_SUCH_PERSONA: &str = "This project has no such persona.";
const NO_SUCH_MARKET: &str = "Add this market to the project first.";
const NO_SUCH_INTENT: &str = "Choose an intent: learn, compare, choose or use.";
const NO_SUCH_STAGE: &str = "Choose a stage: awareness, consideration, decision or retention.";
const WRONG_LANGUAGE: &str = "Write the language as a code such as en, de or pt-BR.";
const NO_SUCH_GROUP: &str =
    "A variant goes under a prompt of this project that is no variant itself.";
const HAS_VARIANTS: &str = "This prompt has variants of its own. Move them first.";

/// A prompt and whether it is asked now.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PromptView {
    pub(crate) id: Uuid,
    /// The prompt this one is a variant of: another wording of the same question, counted in its group.
    pub(crate) parent_id: Option<Uuid>,
    pub(crate) text: String,
    /// Two letters, such as `DE`: where it is asked from.
    pub(crate) country: String,
    /// The language it is written and asked in, such as `de`.
    pub(crate) language: String,
    /// `worked_out` from its words, again with every new text, or chosen by a `person`.
    pub(crate) language_set_by: String,
    pub(crate) persona_id: Option<Uuid>,
    /// In order of the alphabet.
    pub(crate) tags: Vec<String>,
    /// Whether a person keeps it on.
    pub(crate) enabled: bool,
    /// Whether it is asked: on, and among the oldest that the plan's number allows.
    pub(crate) asked: bool,
    /// Whether it names the brand.
    pub(crate) branded: bool,
    /// `worked_out` from the brand's names, again whenever they change, or set by a `person`.
    pub(crate) branded_set_by: String,
    /// What the buyer wants from the answer: `learn`, `compare`, `choose` or `use`. None while it waits for the model.
    pub(crate) intent: Option<String>,
    /// `worked_out` by the model, again when the text changes, or set by a `person`. None while it waits.
    pub(crate) intent_set_by: Option<String>,
    /// How far the buyer is from buying: `awareness`, `consideration`, `decision` or `retention`. None while it waits for
    /// the model.
    pub(crate) stage: Option<String>,
    /// `worked_out` by the model, again when the text changes, or set by a `person`. None while it waits.
    pub(crate) stage_set_by: Option<String>,
    /// `person`, `setup`, `suggested`, `translated` or `imported`.
    pub(crate) source: String,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) created_at: OffsetDateTime,
}

/// How many prompts of a project name the brand, and how many do not.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BrandSplit {
    pub(crate) branded: u32,
    pub(crate) unbranded: u32,
}

/// The prompts of a project, the oldest first.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PromptsView {
    /// How many prompts of the project the plan asks.
    pub(crate) cap: u32,
    /// How many are asked now.
    pub(crate) asked: u32,
    /// Over every prompt of the project, whatever the filter.
    pub(crate) split: BrandSplit,
    pub(crate) prompts: Vec<PromptView>,
}

/// Which prompts to list.
#[derive(Debug, Clone, Default, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct PromptsQuery {
    /// Only the prompts that name the brand, or only those that do not.
    #[serde(default)]
    pub(crate) branded: Option<bool>,
    /// Only the prompts of this intent: `learn`, `compare`, `choose` or `use`.
    #[serde(default)]
    pub(crate) intent: Option<String>,
    /// Only the prompts of this stage: `awareness`, `consideration`, `decision` or `retention`.
    #[serde(default)]
    pub(crate) stage: Option<String>,
}

/// One prompt a person adds. Without a country, it is asked from the default market of the project.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PromptInput {
    /// At most 300 characters.
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) country: Option<String>,
    /// The language it is written in, such as `de`. Without it, it is found from the words.
    #[serde(default)]
    pub(crate) language: Option<String>,
    #[serde(default)]
    pub(crate) persona_id: Option<Uuid>,
    /// At most 10, each at most 60 characters.
    #[serde(default)]
    pub(crate) tags: Vec<String>,
    /// Whether it is a suggestion a person read and kept.
    #[serde(default)]
    pub(crate) suggested: bool,
}

/// Many prompts at once, one a line, all asked from one market, with one persona and the same tags.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PasteInput {
    /// At most 1,000 lines.
    pub(crate) lines: String,
    #[serde(default)]
    pub(crate) country: Option<String>,
    #[serde(default)]
    pub(crate) persona_id: Option<Uuid>,
    #[serde(default)]
    pub(crate) tags: Vec<String>,
}

/// A line that was not saved, and why.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SkippedLine {
    /// Counted from 1.
    pub(crate) line: usize,
    pub(crate) text: String,
    /// `empty`, `repeat`, `too_long` or `over_cap`.
    pub(crate) reason: String,
    /// What a person reads.
    pub(crate) sentence: String,
}

/// What a paste saved and left out.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PasteReport {
    pub(crate) saved: usize,
    pub(crate) skipped: Vec<SkippedLine>,
    /// The prompts of the project after the paste.
    pub(crate) prompts: PromptsView,
}

/// What a person changes of a prompt. A member left out stays as it is; a `personaId` of null takes the persona away.
#[derive(Debug, Clone, Default, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PromptChangeInput {
    #[serde(default)]
    pub(crate) text: Option<String>,
    #[serde(default)]
    pub(crate) enabled: Option<bool>,
    #[serde(default, deserialize_with = "persona_change")]
    #[schema(value_type = Option<Uuid>)]
    #[schemars(with = "Option<Uuid>")]
    pub(crate) persona_id: PersonaChange,
    #[serde(default)]
    pub(crate) tags: Option<Vec<String>>,
    /// True or false sets by hand whether the prompt names the brand; null has it worked out from the brand's names again.
    #[serde(default, deserialize_with = "branded_change")]
    #[schema(value_type = Option<bool>)]
    #[schemars(with = "Option<bool>")]
    pub(crate) branded: BrandedInput,
    /// `learn`, `compare`, `choose` or `use` sets the intent by hand; null has the model label it again.
    #[serde(default, deserialize_with = "label_change")]
    #[schema(value_type = Option<String>)]
    #[schemars(with = "Option<String>")]
    pub(crate) intent: LabelInput,
    /// `awareness`, `consideration`, `decision` or `retention` sets the stage by hand; null has the model label it again.
    #[serde(default, deserialize_with = "label_change")]
    #[schema(value_type = Option<String>)]
    #[schemars(with = "Option<String>")]
    pub(crate) stage: LabelInput,
    /// A code such as `de` sets the language by hand; null has it found from the words again.
    #[serde(default, deserialize_with = "language_change")]
    #[schema(value_type = Option<String>)]
    #[schemars(with = "Option<String>")]
    pub(crate) language: LabelInput,
    /// The prompt this one becomes a variant of; null makes it a prompt of its own.
    #[serde(default, deserialize_with = "parent_change")]
    #[schema(value_type = Option<Uuid>)]
    #[schemars(with = "Option<Uuid>")]
    pub(crate) parent_id: ParentChange,
}

/// A code sets the language by hand, null has it found again; a member left out keeps it by its default.
fn language_change<'de, D: Deserializer<'de>>(deserializer: D) -> Result<LabelInput, D::Error> {
    label_change(deserializer)
}

/// A prompt given, or null to make it a prompt of its own; a member left out keeps it by its default.
fn parent_change<'de, D: Deserializer<'de>>(deserializer: D) -> Result<ParentChange, D::Error> {
    let given = Option::<Uuid>::deserialize(deserializer)?;
    Ok(given.map_or(ParentChange::Clear, ParentChange::Set))
}

/// A language a person wrote, as it is kept, or the refusal that names the form it takes.
pub(super) fn chosen_language(written: &str) -> Result<String, Problem> {
    language_code(written).ok_or_else(|| Problem::new(422, "invalid_language", WRONG_LANGUAGE))
}

/// What a person asks of the intent or the stage of a prompt.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum LabelInput {
    #[default]
    Keep,
    Again,
    ByHand(String),
}

/// A value sets by hand, null has the model label it again; a member left out keeps it by its default.
fn label_change<'de, D: Deserializer<'de>>(deserializer: D) -> Result<LabelInput, D::Error> {
    let given = Option::<String>::deserialize(deserializer)?;
    Ok(given.map_or(LabelInput::Again, LabelInput::ByHand))
}

/// The change of a label, refused when a person gives a value that is none of `keys`.
fn chosen_label(
    input: &LabelInput,
    keys: &[&'static str],
    (code, sentence): (&'static str, &'static str),
) -> Result<LabelChange, Problem> {
    match input {
        LabelInput::Keep => Ok(LabelChange::Keep),
        LabelInput::Again => Ok(LabelChange::Again),
        LabelInput::ByHand(given) => keys
            .iter()
            .find(|key| **key == given.trim())
            .map(|key| LabelChange::ByHand(key))
            .ok_or_else(|| Problem::new(422, code, sentence)),
    }
}

/// What a person asks of whether a prompt names the brand.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum BrandedInput {
    #[default]
    Keep,
    WorkOut,
    ByHand(bool),
}

/// A value sets by hand, null works it out again; a member left out keeps it by its default.
fn branded_change<'de, D: Deserializer<'de>>(deserializer: D) -> Result<BrandedInput, D::Error> {
    let given = Option::<bool>::deserialize(deserializer)?;
    Ok(given.map_or(BrandedInput::WorkOut, BrandedInput::ByHand))
}

/// A persona given, or null to take it away; a member left out keeps it by its default.
fn persona_change<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PersonaChange, D::Error> {
    let given = Option::<Uuid>::deserialize(deserializer)?;
    Ok(given.map_or(PersonaChange::Clear, PersonaChange::Set))
}

pub(crate) fn list_prompts_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_visibility_prompts"))
        .description("List the prompts of a project for answer-engine visibility, the oldest first, with their tags, whether each is asked under the plan's number, whether it names the brand, and its intent and buying stage. Can list only branded or only unbranded prompts, or only one intent or stage.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn add_prompt_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("add_visibility_prompt"))
        .undone_by(
            Undo::by(ToolName::from_static("update_visibility_prompt"))
                .answer("promptId", "id")
                .fixed("enabled", false),
        )
        .changes(super::shown::asked_as("Asks this question from now on."))
        .no_outside_text()
        .description("Add one prompt to a project, with a market, a persona and tags if wanted.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn paste_prompts_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("add_visibility_prompts"))
        .changes(super::shown::asked_as("Asks these questions from now on."))
        .description("Add up to 1,000 prompts to a project at once, one a line. Empty lines, repeats, lines over 300 characters and lines past the plan's number are left out and named in the answer.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn change_prompt_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("update_visibility_prompt"))
        .changes(super::shown::prompt_changed("Changes this question."))
        .description("Change a prompt: its text, whether it is on, its persona, its tags, whether it names the brand, its intent and buying stage, or its language, each set by hand or worked out again; or move it under another prompt as a variant. A prompt turned off keeps its answers.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
        .rename(Member::path("promptId"), "promptId")
}

pub(super) async fn cap_of(cx: &ModuleContext, caller: &Principal) -> ApiResult<u32> {
    let cap: PromptCap = cx.settings(&TenantScope::of(caller)).await?;
    Ok(cap.prompts)
}

pub(super) fn standing(rows: &[prompt::Model]) -> Vec<Standing> {
    let standing = rows.iter().map(|row| Standing {
        id: row.id,
        enabled: row.enabled,
    });
    standing.collect()
}

const fn source_name(source: PromptSource) -> &'static str {
    match source {
        PromptSource::Person => "person",
        PromptSource::Setup => "setup",
        PromptSource::Suggested => "suggested",
        PromptSource::Translated => "translated",
        PromptSource::Imported => "imported",
    }
}

const fn set_by_name(set_by: SetBy) -> &'static str {
    match set_by {
        SetBy::Person => "person",
        SetBy::WorkedOut => "worked_out",
    }
}

fn split_of(rows: &[prompt::Model]) -> BrandSplit {
    let branded = rows.iter().filter(|row| row.branded).count();
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    BrandSplit {
        branded: count(branded),
        unbranded: count(rows.len() - branded),
    }
}

pub(super) fn view(
    row: prompt::Model,
    tags: &mut BTreeMap<Uuid, Vec<String>>,
    asked: &HashSet<Uuid>,
) -> PromptView {
    PromptView {
        id: row.id,
        parent_id: row.parent_id,
        asked: asked.contains(&row.id),
        tags: tags.remove(&row.id).unwrap_or_default(),
        text: row.text,
        country: row.country,
        language: row.language,
        language_set_by: set_by_name(row.language_set_by).to_owned(),
        persona_id: row.persona_id,
        enabled: row.enabled,
        branded: row.branded,
        branded_set_by: set_by_name(row.branded_set_by).to_owned(),
        intent: row.intent,
        intent_set_by: row
            .intent_set_by
            .map(|set_by| set_by_name(set_by).to_owned()),
        stage: row.stage,
        stage_set_by: row
            .stage_set_by
            .map(|set_by| set_by_name(set_by).to_owned()),
        source: source_name(row.source).to_owned(),
        created_at: row.created_at,
    }
}

/// Whether a row is of the label a filter asks for; every row when it asks none.
fn of_label(label: Option<&String>, wanted: Option<&String>) -> bool {
    wanted.is_none_or(|wanted| label == Some(wanted))
}

pub(super) async fn listed(
    opened: &Opened,
    cap: u32,
    filter: &PromptsQuery,
) -> ApiResult<PromptsView> {
    let rows = prompts_of(&opened.txn, opened.project).await?;
    let mut tags = tags_of(&opened.txn, opened.project).await?;
    let asked = prompts::asked(&standing(&rows), cap);
    let split = split_of(&rows);
    let wanted = rows.into_iter().filter(|row| {
        filter.branded.is_none_or(|branded| row.branded == branded)
            && of_label(row.intent.as_ref(), filter.intent.as_ref())
            && of_label(row.stage.as_ref(), filter.stage.as_ref())
    });
    let prompts = wanted.map(|row| view(row, &mut tags, &asked)).collect();
    Ok(PromptsView {
        cap,
        asked: u32::try_from(asked.len()).unwrap_or(u32::MAX),
        split,
        prompts,
    })
}

/// The markets of the project, or its own market when it has none saved.
pub(super) async fn project_markets(opened: &Opened) -> ApiResult<Vec<MarketView>> {
    let saved = markets_of(&opened.txn, opened.project).await?;
    Ok(markets_or_own(saved, &opened.site).markets)
}

/// The languages the markets of the project name.
pub(super) async fn market_languages(opened: &Opened) -> ApiResult<Vec<String>> {
    let markets = project_markets(opened).await?;
    Ok(markets.into_iter().map(|market| market.language).collect())
}

/// The language of a new text: the one a person chose, else the one its words show among the project's markets, else
/// the language of its market.
pub(super) async fn language_of(
    opened: &Opened,
    text: &str,
    chosen: Option<&str>,
    market_language: &str,
) -> ApiResult<(String, SetBy)> {
    if let Some(chosen) = chosen {
        return Ok((chosen_language(chosen)?, SetBy::Person));
    }
    let languages = market_languages(opened).await?;
    let languages: Vec<&str> = languages.iter().map(String::as_str).collect();
    Ok((
        found_language(text, &languages, market_language),
        SetBy::WorkedOut,
    ))
}

/// The country and language a prompt is asked in: a market of the project, the default one when no country is given.
pub(super) async fn market_of(
    opened: &Opened,
    country: Option<&str>,
) -> ApiResult<(String, String)> {
    let saved = markets_of(&opened.txn, opened.project).await?;
    let markets = markets_or_own(saved, &opened.site).markets;
    let found = match country {
        Some(country) => markets
            .into_iter()
            .find(|market| market.country.eq_ignore_ascii_case(country.trim())),
        None => markets.into_iter().find(|market| market.is_default),
    };
    let market = found.ok_or_else(|| Problem::new(422, "unknown_market", NO_SUCH_MARKET))?;
    Ok((market.country, market.language))
}

async fn checked_persona(opened: &Opened, persona: Option<Uuid>) -> ApiResult<Option<Uuid>> {
    let Some(id) = persona else {
        return Ok(None);
    };
    if !has_persona(&opened.txn, opened.project, id).await? {
        return Err(Problem::new(422, "unknown_persona", NO_SUCH_PERSONA).into());
    }
    Ok(Some(id))
}

pub(super) fn writer<'a>(cx: &'a ModuleContext, opened: &'a Opened) -> Writer<'a> {
    Writer {
        txn: &opened.txn,
        ids: cx.ids(),
        now: cx.now(),
        project: opened.project,
    }
}

/// The keys of the prompts asked from a country, to find a repeat.
pub(super) fn keys_in(rows: &[prompt::Model], country: &str) -> HashSet<String> {
    let same = rows.iter().filter(|row| row.country == country);
    same.map(|row| row.text_key.clone()).collect()
}

/// List the prompts of a project
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/prompts",
    operation_id = "listVisibilityPrompts",
    params(("id" = Uuid, Path, description = "The project."), PromptsQuery),
    responses((status = 200, description = "The prompts, the oldest first.", body = PromptsView))
)]
pub(crate) async fn list_visibility_prompts(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Query(query): Query<PromptsQuery>,
) -> ApiResult<Json<PromptsView>> {
    let cap = cap_of(&cx, &caller).await?;
    let opened = open(&cx, &caller, id).await?;
    Ok(Json(listed(&opened, cap, &query).await?))
}

/// Add a prompt to a project
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/visibility/prompts",
    operation_id = "addVisibilityPrompt",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = PromptInput,
    responses(
        (status = 201, description = "The prompt as saved.", body = PromptView),
        (status = 409, description = "The project has this prompt already, or asks as many as its plan allows.")
    )
)]
pub(crate) async fn add_visibility_prompt(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<PromptInput>,
) -> ApiResult<(StatusCode, Json<PromptView>)> {
    let (text, key) = prompts::written(&input.text)?;
    let tags = prompts::tags(&input.tags)?;
    let cap = cap_of(&cx, &caller).await?;
    let opened = open(&cx, &caller, id).await?;
    let (country, language) = market_of(&opened, input.country.as_deref()).await?;
    let persona = checked_persona(&opened, input.persona_id).await?;
    let rows = prompts_of(&opened.txn, opened.project).await?;
    if keys_in(&rows, &country).contains(&key) {
        return Err(prompts::already_saved().into());
    }
    if prompts::room(&standing(&rows), cap) == 0 {
        return Err(Problem::conflict("over_cap", Skip::OverCap.sentence(cap)).into());
    }
    let (language, language_set_by) =
        language_of(&opened, &text, input.language.as_deref(), &language).await?;
    let names = brand_names(&opened.txn, opened.project).await?;
    let new = NewPrompt {
        branded: names_brand(&text, &names),
        text,
        key,
        country,
        language,
        language_set_by,
        persona,
        tags,
        parent: None,
        source: if input.suggested {
            PromptSource::Suggested
        } else {
            PromptSource::Person
        },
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

/// Add many prompts to a project at once
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/visibility/prompts/paste",
    operation_id = "pasteVisibilityPrompts",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = PasteInput,
    responses((status = 200, description = "What was saved and each line left out, with why.", body = PasteReport))
)]
pub(crate) async fn paste_visibility_prompts(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<PasteInput>,
) -> ApiResult<Json<PasteReport>> {
    let tags = prompts::tags(&input.tags)?;
    let cap = cap_of(&cx, &caller).await?;
    let opened = open(&cx, &caller, id).await?;
    let (country, language) = market_of(&opened, input.country.as_deref()).await?;
    let persona = checked_persona(&opened, input.persona_id).await?;
    let rows = prompts_of(&opened.txn, opened.project).await?;
    let room = prompts::room(&standing(&rows), cap);
    let pasted = prompts::paste(&input.lines, &keys_in(&rows, &country), room)?;
    let names = brand_names(&opened.txn, opened.project).await?;
    let languages = market_languages(&opened).await?;
    let languages: Vec<&str> = languages.iter().map(String::as_str).collect();
    let new = pasted.kept.into_iter().map(|line| NewPrompt {
        branded: names_brand(&line.text, &names),
        language: found_language(&line.text, &languages, &language),
        language_set_by: SetBy::WorkedOut,
        text: line.text,
        key: line.key,
        country: country.clone(),
        persona,
        tags: tags.clone(),
        parent: None,
        source: PromptSource::Person,
    });
    let added = writer(&cx, &opened).add_prompts(new.collect()).await?;
    if !added.is_empty() {
        cx.jobs()
            .add(&opened.txn, after_save(opened.project, cx.now()))
            .await?;
    }
    let list = listed(&opened, cap, &PromptsQuery::default()).await?;
    opened.txn.commit().await?;
    let skipped = pasted.skipped.into_iter().map(|line| SkippedLine {
        line: line.line,
        text: line.text,
        reason: line.why.name().to_owned(),
        sentence: line.why.sentence(cap),
    });
    Ok(Json(PasteReport {
        saved: added.len(),
        skipped: skipped.collect(),
        prompts: list,
    }))
}

/// Change a prompt
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}/visibility/prompts/{promptId}",
    operation_id = "updateVisibilityPrompt",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("promptId" = Uuid, Path, description = "The prompt.")
    ),
    request_body = PromptChangeInput,
    responses(
        (status = 200, description = "The prompt as saved.", body = PromptView),
        (status = 404, description = "The project has no such prompt."),
        (status = 409, description = "The project has a prompt with this text already.")
    )
)]
pub(crate) async fn update_visibility_prompt(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, prompt_id)): Path<(Uuid, Uuid)>,
    Body(input): Body<PromptChangeInput>,
) -> ApiResult<Json<PromptView>> {
    let text = input.text.as_deref().map(prompts::written).transpose()?;
    let tags = input.tags.as_deref().map(prompts::tags).transpose()?;
    let intent = chosen_label(
        &input.intent,
        &Intent::ALL.map(Intent::key),
        ("invalid_intent", NO_SUCH_INTENT),
    )?;
    let stage = chosen_label(
        &input.stage,
        &Stage::ALL.map(Stage::key),
        ("invalid_stage", NO_SUCH_STAGE),
    )?;
    let chosen = match &input.language {
        LabelInput::ByHand(written) => Some(chosen_language(written)?),
        LabelInput::Keep | LabelInput::Again => None,
    };
    let cap = cap_of(&cx, &caller).await?;
    let opened = open(&cx, &caller, id).await?;
    let rows = prompts_of(&opened.txn, opened.project).await?;
    let found = rows.iter().find(|row| row.id == prompt_id);
    let found = found.ok_or_else(|| Problem::not_found(NO_SUCH_PROMPT))?;
    if let Some((_, key)) = &text {
        let others = rows
            .iter()
            .filter(|row| row.id != prompt_id && row.country == found.country);
        if others.into_iter().any(|row| &row.text_key == key) {
            return Err(prompts::already_saved().into());
        }
    }
    if let PersonaChange::Set(persona) = input.persona_id {
        checked_persona(&opened, Some(persona)).await?;
    }
    if let ParentChange::Set(parent) = input.parent_id {
        checked_group(&rows, prompt_id, parent)?;
    }
    let names = brand_names(&opened.txn, opened.project).await?;
    let text_after = text.as_ref().map_or(found.text.as_str(), |(text, _)| text);
    let branded = match input.branded {
        BrandedInput::ByHand(branded) => BrandedChange::ByHand(branded),
        BrandedInput::WorkOut => BrandedChange::WorkedOut(names_brand(text_after, &names)),
        BrandedInput::Keep if text.is_some() && found.branded_set_by == SetBy::WorkedOut => {
            BrandedChange::WorkedOut(names_brand(text_after, &names))
        }
        BrandedInput::Keep => BrandedChange::Keep,
    };
    let finds = input.language == LabelInput::Again
        || (text.is_some() && found.language_set_by == SetBy::WorkedOut);
    let language = match chosen {
        Some(chosen) => LanguageChange::ByHand(chosen),
        None if finds => {
            let market = market_of(&opened, Some(&found.country)).await;
            let market = market.map_or_else(|_| found.language.clone(), |(_, language)| language);
            let languages = market_languages(&opened).await?;
            let languages: Vec<&str> = languages.iter().map(String::as_str).collect();
            LanguageChange::WorkedOut(found_language(text_after, &languages, &market))
        }
        None => LanguageChange::Keep,
    };
    let change = PromptChange {
        text,
        enabled: input.enabled,
        persona: input.persona_id,
        tags,
        branded,
        intent,
        stage,
        language,
        parent: input.parent_id,
    };
    let changed = writer(&cx, &opened)
        .change_prompt(prompt_id, change)
        .await?;
    let changed = changed.ok_or_else(|| Problem::not_found(NO_SUCH_PROMPT))?;
    if changed.intent_set_by.is_none() || changed.stage_set_by.is_none() {
        cx.jobs()
            .add(&opened.txn, after_save(opened.project, cx.now()))
            .await?;
    }
    let mut list = listed(&opened, cap, &PromptsQuery::default()).await?;
    opened.txn.commit().await?;
    let saved = list.prompts.iter().position(|one| one.id == prompt_id);
    let saved = saved
        .map(|at| list.prompts.swap_remove(at))
        .ok_or_else(Problem::internal)?;
    Ok(Json(saved))
}

/// Whether a prompt may become a variant of `parent`: the parent is another prompt of the project and no variant itself,
/// and the prompt has no variants of its own.
fn checked_group(rows: &[prompt::Model], prompt: Uuid, parent: Uuid) -> Result<(), Problem> {
    let found = rows.iter().find(|row| row.id == parent);
    let is_top = found.is_some_and(|row| row.parent_id.is_none());
    if parent == prompt || !is_top {
        return Err(Problem::new(422, "invalid_group", NO_SUCH_GROUP));
    }
    if rows.iter().any(|row| row.parent_id == Some(prompt)) {
        return Err(Problem::conflict("has_variants", HAS_VARIANTS));
    }
    Ok(())
}
