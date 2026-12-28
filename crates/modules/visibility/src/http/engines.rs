// SPDX-License-Identifier: Apache-2.0
//! The engines of a project, the routes connected plugins offer, and what tracking costs a month before it is saved.

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::State;
use ever_pinler_answer_engine_api::{EngineKind as RouteKind, Route, SearchesOffer};
use ever_pinler_auth::SignedIn;
use ever_pinler_core::contract::Nothing;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::markets::{MarketView, markets_or_own};
use super::{Opened, open};
use crate::domain::cost::{Planned, Projection, per_sample, project};
use crate::engines::answer_engines;
use crate::planning::plan_soon;
use crate::settings::{Prices, PromptCap};
use crate::store::companies::{a_model_reads, brand_row};
use crate::store::engines::{EngineWrite, Writer, engines_of, markets_of, prompts_asked};
use crate::store::outcomes::{Outcomes, by_engine};
use crate::tables::kinds::EngineKind;
use crate::tables::setup::engine;

/// The most samples a day when the operator set nothing.
const MOST_SAMPLES: u32 = 7;

/// A route a connected plugin offers.
#[derive(Debug, Clone)]
struct Offered {
    plugin: String,
    route: Route,
}

/// Whether a market is asked from its own country on an engine.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ReachView {
    pub(crate) country: String,
    pub(crate) language: String,
    /// The engine cannot ask from this country and answers from its default place; every figure of it says so.
    pub(crate) default_place: bool,
}

/// An engine of the project, or one a connected plugin offers.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EngineView {
    pub(crate) plugin: String,
    pub(crate) route: String,
    pub(crate) title: String,
    /// `app`, `model` or `model_search`.
    pub(crate) kind: String,
    /// `shown`, `hidden` or `not_offered`.
    pub(crate) searches: String,
    /// The price of one answer asked at once, in millionths of a US dollar.
    pub(crate) fast_micros: u64,
    /// The price in the slow queue, for an engine that has one.
    pub(crate) slow_micros: Option<u64>,
    /// Whether the project has it.
    pub(crate) saved: bool,
    pub(crate) enabled: bool,
    /// As saved, or what fits its kind: 3 for models, 1 for apps.
    pub(crate) samples_per_day: u32,
    /// False when no connected plugin offers it any more.
    pub(crate) offered: bool,
    pub(crate) markets: Vec<ReachView>,
    /// How its answers of the last 30 days ended.
    pub(crate) outcomes: OutcomesView,
}

/// How the answers of an engine ended. A refusal is no mention; "knows nothing" is an answer that names the brand only
/// to say the engine does not know it.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OutcomesView {
    pub(crate) answered: u64,
    pub(crate) refused: u64,
    /// Answers with no text, which are not checked.
    pub(crate) empty: u64,
    /// Answered, and the engine said it does not know the brand.
    pub(crate) knows_nothing: u64,
    /// Refused over answered and refused, from 0 to 1; none before the first answer.
    pub(crate) refusal_rate: Option<f64>,
}

/// How far back the outcomes of an engine look.
const OUTCOMES_DAYS: i64 = 30;

fn outcomes_view(outcomes: Outcomes) -> OutcomesView {
    OutcomesView {
        answered: outcomes.answered,
        refused: outcomes.refused,
        empty: outcomes.empty,
        knows_nothing: outcomes.knows_nothing,
        refusal_rate: outcomes.refusal_rate(),
    }
}

/// What one engine costs a month.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EngineCostView {
    pub(crate) route: String,
    pub(crate) samples_per_month: u64,
    pub(crate) monthly_micros: u64,
}

/// What tracking costs, in millionths of a US dollar.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ProjectionView {
    pub(crate) prompts: u64,
    pub(crate) samples_per_month: u64,
    pub(crate) monthly_micros: u64,
    /// Every prompt asked once of every engine, at once.
    pub(crate) run_now_micros: u64,
    /// What the judge adds to each answer; zero when answers are judged by names alone.
    pub(crate) judge_micros: u64,
    pub(crate) engines: Vec<EngineCostView>,
}

/// The engines of a project with what they cost.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EnginesView {
    pub(crate) engines: Vec<EngineView>,
    /// For the engines that are on.
    pub(crate) projection: ProjectionView,
}

/// An engine a person chooses.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct EngineChoice {
    pub(crate) plugin: String,
    pub(crate) route: String,
    pub(crate) samples_per_day: u32,
    #[serde(default = "on")]
    pub(crate) enabled: bool,
}

const fn on() -> bool {
    true
}

/// The engines a person chooses.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct EnginesInput {
    pub(crate) engines: Vec<EngineChoice>,
}

const fn kind_name(kind: RouteKind) -> &'static str {
    match kind {
        RouteKind::App => "app",
        RouteKind::Model => "model",
        RouteKind::ModelSearch => "model_search",
    }
}

const fn searches_name(searches: SearchesOffer) -> &'static str {
    match searches {
        SearchesOffer::Shown => "shown",
        SearchesOffer::Hidden => "hidden",
        SearchesOffer::NotOffered => "not_offered",
    }
}

const fn suggested_samples(kind: RouteKind) -> u32 {
    match kind {
        RouteKind::App => 1,
        RouteKind::Model | RouteKind::ModelSearch => 3,
    }
}

/// Every route of every engine the workspace can ask. A plugin that cannot say its routes now is left out, and a route
/// a plugin serves twice, as an engine and through its research, counts once.
async fn offered(cx: &ModuleContext, caller: &Principal) -> ApiResult<Vec<Offered>> {
    let scope = TenantScope::of(caller);
    let found = answer_engines(cx, &scope).await?;
    let call = cx.call(&caller.workspace);
    let mut offered: Vec<Offered> = Vec::new();
    for one in found {
        let Ok(routes) = one.engine.routes(&call, Nothing {}).await else {
            continue;
        };
        for route in routes.routes {
            let known = offered
                .iter()
                .any(|seen| seen.plugin == one.plugin && seen.route.id == route.id);
            if !known {
                let plugin = one.plugin.clone();
                offered.push(Offered { plugin, route });
            }
        }
    }
    Ok(offered)
}

/// How the answers of each saved engine ended.
type Ended = BTreeMap<Uuid, Outcomes>;

fn ended_of(ended: &Ended, saved: Option<&engine::Model>) -> OutcomesView {
    let outcomes = saved.and_then(|row| ended.get(&row.id).copied());
    outcomes_view(outcomes.unwrap_or_default())
}

fn view(
    offer: &Offered,
    saved: Option<&engine::Model>,
    markets: &[MarketView],
    ended: &Ended,
) -> EngineView {
    let route = &offer.route;
    let reach = markets.iter().map(|market| ReachView {
        country: market.country.clone(),
        language: market.language.clone(),
        default_place: !route.places.reaches(&market.country),
    });
    let samples = saved.and_then(|row| u32::try_from(row.samples_per_day).ok());
    EngineView {
        plugin: offer.plugin.clone(),
        route: route.id.clone(),
        title: route.title.clone(),
        kind: kind_name(route.kind).to_owned(),
        searches: searches_name(route.searches).to_owned(),
        fast_micros: route.price.fast_micros,
        slow_micros: route.price.slow_micros,
        saved: saved.is_some(),
        enabled: saved.is_some_and(|row| row.enabled),
        samples_per_day: samples.unwrap_or_else(|| suggested_samples(route.kind)),
        offered: true,
        markets: reach.collect(),
        outcomes: ended_of(ended, saved),
    }
}

/// A saved engine no connected plugin offers any more.
fn gone(row: &engine::Model, ended: &Ended) -> EngineView {
    let kind = match row.kind {
        EngineKind::App => "app",
        EngineKind::Model => "model",
        EngineKind::ModelSearch => "model_search",
    };
    EngineView {
        plugin: row.plugin_id.clone(),
        route: row.engine_key.clone(),
        title: row.engine_key.clone(),
        kind: kind.to_owned(),
        searches: "not_offered".to_owned(),
        fast_micros: 0,
        slow_micros: None,
        saved: true,
        enabled: row.enabled,
        samples_per_day: u32::try_from(row.samples_per_day).unwrap_or(1),
        offered: false,
        markets: Vec::new(),
        outcomes: ended_of(ended, Some(row)),
    }
}

fn find<'a>(offered: &'a [Offered], plugin: &str, route: &str) -> Option<&'a Offered> {
    offered
        .iter()
        .find(|one| one.plugin == plugin && one.route.id == route)
}

fn projection_view(projection: Projection, judge_micros: u64) -> ProjectionView {
    let engines = projection.engines.into_iter().map(|one| EngineCostView {
        route: one.key,
        samples_per_month: one.samples_per_month,
        monthly_micros: one.monthly_micros,
    });
    ProjectionView {
        prompts: projection.prompts,
        samples_per_month: projection.samples_per_month,
        monthly_micros: projection.monthly_micros,
        run_now_micros: projection.run_now_micros,
        judge_micros,
        engines: engines.collect(),
    }
}

/// What the judge adds to an answer: nothing while answers are judged by names alone.
pub(super) async fn judge_micros(
    cx: &ModuleContext,
    caller: &Principal,
    opened: &Opened,
) -> ApiResult<u64> {
    let brand = brand_row(&opened.txn, opened.project).await?;
    if !a_model_reads(brand.as_ref()) {
        return Ok(0);
    }
    let prices: Prices = cx.settings(&TenantScope::of(caller)).await?;
    Ok(prices.judge_micros())
}

/// The prompts that are on, up to the plan's number: those that are asked.
async fn asked_prompts(cx: &ModuleContext, caller: &Principal, opened: &Opened) -> ApiResult<u64> {
    let cap: PromptCap = cx.settings(&TenantScope::of(caller)).await?;
    let on = prompts_asked(&opened.txn, opened.project).await?;
    Ok(on.min(u64::from(cap.prompts)))
}

/// The engines as chosen, checked against the routes that are offered and the most samples a day.
fn chosen(
    cx: &ModuleContext,
    input: &EnginesInput,
    offered: &[Offered],
) -> Result<Vec<(EngineWrite, Planned)>, Problem> {
    let most = cx
        .env()
        .parse::<u32>("PINLER_VISIBILITY_MAX_SAMPLES_PER_DAY")
        .ok()
        .flatten();
    let most = most.unwrap_or(MOST_SAMPLES);
    let mut seen = BTreeSet::new();
    let mut kept = Vec::new();
    for choice in &input.engines {
        let Some(offer) = find(offered, &choice.plugin, &choice.route) else {
            let sentence = format!("No connected plugin offers the engine {}.", choice.route);
            return Err(Problem::new(422, "unknown_engine", sentence));
        };
        if !(1..=most).contains(&choice.samples_per_day) {
            let sentence = format!("Samples a day run from 1 to {most}.");
            return Err(Problem::new(422, "invalid_samples", sentence));
        }
        if !seen.insert(choice.route.clone()) {
            let sentence = format!("The engine {} is chosen twice.", choice.route);
            return Err(Problem::new(422, "engine_twice", sentence));
        }
        let samples = i32::try_from(choice.samples_per_day).unwrap_or(1);
        let write = EngineWrite {
            key: offer.route.id.clone(),
            plugin: offer.plugin.clone(),
            kind: EngineKind::from(offer.route.kind),
            samples_per_day: samples,
            enabled: choice.enabled,
            sample_micros: None,
            slow: offer.route.has_slow_mode(),
        };
        let planned = Planned {
            key: offer.route.id.clone(),
            samples_per_day: choice.samples_per_day,
            price: offer.route.price,
        };
        kept.push((write, planned));
    }
    Ok(kept)
}

/// The engines of the project and those offered, with the projection of the engines that are on.
async fn engines_view(
    cx: &ModuleContext,
    caller: &Principal,
    opened: &Opened,
    offered: &[Offered],
) -> ApiResult<EnginesView> {
    let saved = engines_of(&opened.txn, opened.project).await?;
    let since = cx.now() - time::Duration::days(OUTCOMES_DAYS);
    let ended = by_engine(&opened.txn, opened.project, since).await?;
    let markets =
        markets_or_own(markets_of(&opened.txn, opened.project).await?, &opened.site).markets;
    let mut engines = Vec::new();
    let mut planned = Vec::new();
    for row in saved.iter().filter(|row| !row.imported) {
        let Some(offer) = find(offered, &row.plugin_id, &row.engine_key) else {
            engines.push(gone(row, &ended));
            continue;
        };
        let shown = view(offer, Some(row), &markets, &ended);
        if shown.enabled {
            planned.push(Planned {
                key: shown.route.clone(),
                samples_per_day: shown.samples_per_day,
                price: offer.route.price,
            });
        }
        engines.push(shown);
    }
    let unsaved = offered
        .iter()
        .filter(|offer| find_saved(&saved, offer).is_none());
    engines.extend(unsaved.map(|offer| view(offer, None, &markets, &ended)));
    let prompts = asked_prompts(cx, caller, opened).await?;
    let judge = judge_micros(cx, caller, opened).await?;
    let projection = projection_view(project(prompts, &planned, judge), judge);
    Ok(EnginesView {
        engines,
        projection,
    })
}

fn find_saved<'a>(saved: &'a [engine::Model], offer: &Offered) -> Option<&'a engine::Model> {
    saved
        .iter()
        .find(|row| row.plugin_id == offer.plugin && row.engine_key == offer.route.id)
}

pub(crate) fn list_engines_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_visibility_engines"))
        .no_outside_text()
        .description("List the answer engines of a project and those its connected plugins offer, with prices, the markets each can ask from, and the monthly cost of the engines that are on.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn save_engines_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("save_visibility_engines"))
        .no_outside_text()
        .description("Choose the answer engines of a project with samples a day each. An engine left out is turned off and keeps its answers.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn project_cost_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("project_visibility_cost"))
        .no_outside_text()
        .description("Work out what a choice of answer engines would cost a month, and a run now, before saving it.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

/// List the engines of a project
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/engines",
    operation_id = "listVisibilityEngines",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The engines saved first, then those offered.", body = EnginesView))
)]
pub(crate) async fn list_visibility_engines(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<EnginesView>> {
    let opened = open(&cx, &caller, id).await?;
    let offered = offered(&cx, &caller).await?;
    Ok(Json(engines_view(&cx, &caller, &opened, &offered).await?))
}

/// Choose the engines of a project
///
/// Every engine must be offered by a plugin the workspace connected. An engine of the project left out is turned off;
/// its answers stay.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/visibility/engines",
    operation_id = "saveVisibilityEngines",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = EnginesInput,
    responses((status = 200, description = "The engines as saved, with what they cost.", body = EnginesView))
)]
pub(crate) async fn save_visibility_engines(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<EnginesInput>,
) -> ApiResult<Json<EnginesView>> {
    let offered = offered(&cx, &caller).await?;
    let chosen = chosen(&cx, &input, &offered)?;
    let opened = open(&cx, &caller, id).await?;
    let judge = judge_micros(&cx, &caller, &opened).await?;
    let priced = chosen.into_iter().map(|(mut write, planned)| {
        write.sample_micros = i64::try_from(per_sample(planned.price, judge)).ok();
        write
    });
    let writer = Writer {
        txn: &opened.txn,
        ids: cx.ids(),
        now: cx.now(),
        project: opened.project,
    };
    writer.save_engines(priced.collect()).await?;
    plan_soon(&cx, &opened.txn, opened.project).await?;
    let view = engines_view(&cx, &caller, &opened, &offered).await?;
    opened.txn.commit().await?;
    Ok(Json(view))
}

/// Work out what a choice of engines costs
///
/// The same choice as for saving, worked out and not saved: per month for the prompts that are on, and for one run now.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/visibility/engines/projection",
    operation_id = "projectVisibilityCost",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = EnginesInput,
    responses((status = 200, description = "What the choice costs.", body = ProjectionView))
)]
pub(crate) async fn project_visibility_cost(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<EnginesInput>,
) -> ApiResult<Json<ProjectionView>> {
    let offered = offered(&cx, &caller).await?;
    let chosen = chosen(&cx, &input, &offered)?;
    let opened = open(&cx, &caller, id).await?;
    let planned: Vec<Planned> = chosen
        .into_iter()
        .filter(|(write, _)| write.enabled)
        .map(|(_, planned)| planned)
        .collect();
    let prompts = asked_prompts(&cx, &caller, &opened).await?;
    let judge = judge_micros(&cx, &caller, &opened).await?;
    Ok(Json(projection_view(
        project(prompts, &planned, judge),
        judge,
    )))
}
