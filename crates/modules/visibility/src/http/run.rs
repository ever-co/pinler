// SPDX-License-Identifier: Apache-2.0
//! Asking one prompt now, price first: what each engine of the project that is on would cost for it, the run once the
//! person agreed to that price, and the slots of the prompt with how each ended.
//!
//! The price comes from each engine's own plugin for this question, asked at once, plus the judge's reading of each
//! answer. A run sends the total the person agreed to; the server works it out again and refuses when it rose, or when
//! it would pass the monthly ceiling of the workspace. An engine that asks the prompt within minutes anyway is left out,
//! so a run never pays twice for the same answer, and so is an engine whose route rests after failures.

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_answer_engine_api::{Mode, Routes};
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
use sea_orm::ActiveEnum;
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::engines::judge_micros;
use super::open;
use super::pause::refuse_while_paused;
use crate::domain::asking::question;
use crate::domain::ceilings::Budget;
use crate::domain::cost::{dollars, run_now};
use crate::domain::schedule::LEAD;
use crate::engines::{Asking, answer_engines};
use crate::sampling;
use crate::settings::{Ceiling, PromptCap};
use crate::store::answers;
use crate::store::budget::budget;
use crate::store::engines::engines_of;
use crate::store::prompts::prompt_of;
use crate::store::slots::{self, AskedNow};
use crate::tables::answers::slot;
use crate::tables::setup::{engine, prompt};

const NO_SUCH_PROMPT: &str = "This project has no such prompt.";
const PROMPT_OFF: &str = "This prompt is off. Turn it on before asking it.";
const NOTHING_TO_ASK: &str = "No engine of the project can ask this prompt now. Turn an engine on, or wait for the answers on their way.";
const ASKED_SOON: &str = "It asks this prompt within minutes anyway; its answer is on the way.";
const NOT_OFFERED: &str = "No connected plugin offers this engine now.";
const NOT_PRICED: &str = "Its plugin cannot price this question now.";
const ROUTE_PAUSED: &str = "It failed five times in a row and rests for up to an hour.";
/// A slot that waited or ran longer than this before now no longer keeps a run from asking its engine.
const STALE: Duration = Duration::hours(1);
/// The most slots the list of a prompt shows.
const MOST_SLOTS: u64 = 100;

/// An engine of the project as a run now of one prompt sees it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RunEngineView {
    pub(crate) plugin: String,
    pub(crate) route: String,
    pub(crate) title: String,
    /// What asking it once costs now, from its plugin, in millionths of a US dollar, without the judge. Empty when it
    /// is left out.
    pub(crate) price_micros: Option<u64>,
    /// It cannot ask from the prompt's country and answers from its default place.
    pub(crate) default_place: bool,
    /// Why it is left out of the run: `asked_soon`, `route_paused`, `not_offered` or `not_priced`.
    pub(crate) left_out: Option<String>,
    /// The same, as a person reads it.
    pub(crate) sentence: Option<String>,
}

/// What a run now of one prompt costs, before it runs.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RunPriceView {
    pub(crate) prompt_id: Uuid,
    /// What the judge adds to each answer, in millionths of a US dollar; zero when answers are judged by names alone.
    pub(crate) judge_micros: u64,
    /// Every engine asked once with the judge's reading: the amount to agree to.
    pub(crate) total_micros: u64,
    /// What is left of the monthly ceiling of the workspace, in millionths of a US dollar; empty when it has none. A run
    /// that costs more is refused.
    pub(crate) left_micros: Option<u64>,
    /// The engines of the project that are on, in the order they were added.
    pub(crate) engines: Vec<RunEngineView>,
}

/// The price a person agreed to.
#[derive(Debug, Clone, Deserialize, ToSchema, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RunNowInput {
    /// The total of the price read just before, in millionths of a US dollar. A run that would cost more is refused.
    pub(crate) price_micros: u64,
}

/// One planned question of a prompt to one engine, and how it ended.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SlotView {
    pub(crate) id: Uuid,
    pub(crate) prompt_id: Uuid,
    /// The route of the engine, as the engines of the project name it.
    pub(crate) route: String,
    pub(crate) plugin: String,
    pub(crate) country: String,
    pub(crate) language: String,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) due_at: OffsetDateTime,
    /// `planned`, `running`, `answered`, `refused`, `empty`, `failed`, `skipped` or `late`.
    pub(crate) state: String,
    /// Why a skipped slot was not asked: `ceiling`, `paused`, `engine_off`, `no_key`, `route_paused` or `module_off`.
    pub(crate) reason: Option<String>,
    /// `fast` or `slow`.
    pub(crate) mode: String,
    /// What the question was expected to cost, in millionths of a US dollar, once its plugin said it.
    pub(crate) price_micros: Option<u64>,
    /// What the supplier said the answer cost, in millionths of a US dollar, when it said it.
    pub(crate) reported_cost_micros: Option<u64>,
    pub(crate) answer_id: Option<Uuid>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) updated_at: OffsetDateTime,
}

/// A run now that was started.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RunNowView {
    /// What it costs, in millionths of a US dollar, as agreed.
    pub(crate) total_micros: u64,
    /// One slot per engine asked, due now.
    pub(crate) slots: Vec<SlotView>,
}

/// The slots of a prompt.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SlotsView {
    /// The latest due first, at most 100.
    pub(crate) slots: Vec<SlotView>,
}

/// What a run reads of the project before any plugin is called.
struct Before {
    prompt: prompt::Model,
    /// The engines that are on.
    engines: Vec<engine::Model>,
    /// The engines that ask the prompt within minutes anyway.
    soon: BTreeSet<Uuid>,
    judge: u64,
    budget: Budget,
    now: OffsetDateTime,
}

/// An engine with its price for the prompt, or why it is left out.
struct Priced {
    view: RunEngineView,
    engine: Uuid,
}

impl Priced {
    fn left_out(row: &engine::Model, title: &str, code: &str, sentence: &str) -> Self {
        let view = RunEngineView {
            plugin: row.plugin_id.clone(),
            route: row.engine_key.clone(),
            title: title.to_owned(),
            price_micros: None,
            default_place: false,
            left_out: Some(code.to_owned()),
            sentence: Some(sentence.to_owned()),
        };
        Self {
            view,
            engine: row.id,
        }
    }

    fn asked(&self) -> Option<AskedNow> {
        let price = self.view.price_micros?;
        Some(AskedNow {
            engine: self.engine,
            price,
        })
    }
}

pub(crate) fn price_run_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("price_visibility_run"))
        .description("Read what asking one prompt now costs: the price of each answer engine of the project that is on, from its plugin, plus the judge, and the total to agree to before running it.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
        .rename(Member::path("promptId"), "promptId")
}

pub(crate) fn run_now_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("run_visibility_now"))
        .changes(super::shown::prompt("Asks this question now."))
        .description("Ask one prompt now on every answer engine of the project that is on, one slot per engine. Read the price first and pass its total: a run that would cost more, or pass the monthly ceiling of the workspace, is refused. This spends money with the engines' suppliers.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
        .rename(Member::path("promptId"), "promptId")
        .priced_by(ToolName::from_static("price_visibility_run"))
}

pub(crate) fn list_slots_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_visibility_slots"))
        .description("List the planned questions of one prompt to the answer engines, the latest due first, with how each ended and what it was expected to cost.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
        .rename(Member::path("promptId"), "promptId")
}

/// Reads the prompt, the engines that are on and what the judge adds; refuses a prompt that is off.
async fn before(
    cx: &ModuleContext,
    caller: &Principal,
    id: Uuid,
    prompt_id: Uuid,
) -> ApiResult<Before> {
    let opened = open(cx, caller, id).await?;
    refuse_while_paused(&opened).await?;
    let prompt = prompt_of(&opened.txn, opened.project, prompt_id).await?;
    let prompt = prompt.ok_or_else(|| Problem::not_found(NO_SUCH_PROMPT))?;
    if !prompt.enabled {
        return Err(Problem::new(409, "prompt_off", PROMPT_OFF).into());
    }
    let engines = engines_of(&opened.txn, opened.project).await?;
    let engines: Vec<engine::Model> = engines.into_iter().filter(|row| row.enabled).collect();
    let now = cx.now();
    let soon = slots::asked_soon(&opened.txn, prompt.id, now, now + LEAD, STALE).await?;
    let judge = judge_micros(cx, caller, &opened).await?;
    let scope = TenantScope::of(caller);
    let ceiling: Ceiling = cx.settings(&scope).await?;
    let cap: PromptCap = cx.settings(&scope).await?;
    let budget = budget(&opened.txn, ceiling.micros(), cap.prompts, now).await?;
    Ok(Before {
        prompt,
        engines,
        soon,
        judge,
        budget,
        now,
    })
}

/// Each engine that is on, priced by its plugin for this question asked at once, or left out with its reason.
async fn priced(cx: &ModuleContext, caller: &Principal, before: &Before) -> ApiResult<Vec<Priced>> {
    if before.engines.is_empty() {
        return Ok(Vec::new());
    }
    let found = answer_engines(cx, &TenantScope::of(caller)).await?;
    let call = cx.call(&caller.workspace);
    let mut offered: Vec<(Asking, Routes)> = Vec::new();
    for asking in found {
        if let Ok(routes) = asking.engine.routes(&call, Nothing {}).await {
            offered.push((asking, routes));
        }
    }
    let mut priced = Vec::new();
    for row in &before.engines {
        let route = offered
            .iter()
            .filter(|(asking, _)| asking.plugin == row.plugin_id)
            .find_map(|(asking, routes)| routes.find(&row.engine_key).map(|route| (asking, route)));
        let Some((asking, route)) = route else {
            priced.push(Priced::left_out(
                row,
                &row.engine_key,
                "not_offered",
                NOT_OFFERED,
            ));
            continue;
        };
        if row.paused_until.is_some_and(|until| until > before.now) {
            let rests = Priced::left_out(row, &route.title, "route_paused", ROUTE_PAUSED);
            priced.push(rests);
            continue;
        }
        if before.soon.contains(&row.id) {
            priced.push(Priced::left_out(
                row,
                &route.title,
                "asked_soon",
                ASKED_SOON,
            ));
            continue;
        }
        let asked = question(&before.prompt, &row.engine_key, Mode::Fast);
        let plan = match asking.engine.plan(&call, asked).await {
            Ok(plan) => plan,
            Err(error) => {
                let sentence = error.person.unwrap_or_else(|| NOT_PRICED.to_owned());
                priced.push(Priced::left_out(row, &route.title, "not_priced", &sentence));
                continue;
            }
        };
        let view = RunEngineView {
            plugin: row.plugin_id.clone(),
            route: row.engine_key.clone(),
            title: route.title.clone(),
            price_micros: Some(plan.price_micros),
            default_place: plan.default_place,
            left_out: None,
            sentence: None,
        };
        priced.push(Priced {
            view,
            engine: row.id,
        });
    }
    Ok(priced)
}

fn total_of(priced: &[Priced], judge: u64) -> u64 {
    let asked: Vec<u64> = priced
        .iter()
        .filter_map(|one| one.view.price_micros)
        .collect();
    run_now(&asked, judge)
}

fn price_changed(total: u64, agreed: u64) -> Problem {
    let sentence = format!(
        "Asking now costs {} US dollars, more than the {} agreed to. Read the price again and ask once more.",
        dollars(total),
        dollars(agreed)
    );
    Problem::new(409, "price_changed", sentence).with("priceMicros", total)
}

fn over_ceiling(total: u64, ceiling: u64, left: u64) -> Problem {
    let sentence = format!(
        "Asking now costs {} US dollars, and only {} are left under this month's ceiling of {}.",
        dollars(total),
        dollars(left),
        dollars(ceiling)
    );
    Problem::new(409, "over_ceiling", sentence).with("leftMicros", left)
}

/// The route and plugin of each engine of the project, by its id.
type Named = BTreeMap<Uuid, (String, String)>;

/// What the supplier said each answer cost, by the answer's id.
type Reported = BTreeMap<Uuid, u64>;

fn named(engines: &[engine::Model]) -> Named {
    let pairs = engines
        .iter()
        .map(|row| (row.id, (row.engine_key.clone(), row.plugin_id.clone())));
    pairs.collect()
}

fn slot_view(row: slot::Model, named: &Named, reported: &Reported) -> SlotView {
    let (route, plugin) = named.get(&row.engine_id).cloned().unwrap_or_default();
    let reported_cost_micros = row.answer_id.and_then(|id| reported.get(&id).copied());
    SlotView {
        id: row.id,
        prompt_id: row.prompt_id,
        route,
        plugin,
        country: row.country,
        language: row.language,
        due_at: row.due_at,
        state: row.state.to_value(),
        reason: row.reason.map(|reason| reason.to_value()),
        mode: row.mode.to_value(),
        price_micros: row
            .price_estimate
            .and_then(|price| u64::try_from(price).ok()),
        reported_cost_micros,
        answer_id: row.answer_id,
        updated_at: row.updated_at,
    }
}

/// Read what asking a prompt now costs
///
/// Each engine of the project that is on, priced by its plugin for this question asked at once, plus the judge's
/// reading of each answer. Nothing is asked.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/prompts/{promptId}/run",
    operation_id = "priceVisibilityRun",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("promptId" = Uuid, Path, description = "The prompt or variant.")
    ),
    responses(
        (status = 200, description = "The price of each engine and the total to agree to.", body = RunPriceView),
        (status = 404, description = "The project has no such prompt."),
        (status = 409, description = "The prompt is off, or the project is paused.")
    )
)]
pub(crate) async fn price_visibility_run(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, prompt_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<RunPriceView>> {
    let before = before(&cx, &caller, id, prompt_id).await?;
    let priced = priced(&cx, &caller, &before).await?;
    let total = total_of(&priced, before.judge);
    Ok(Json(RunPriceView {
        prompt_id,
        judge_micros: before.judge,
        total_micros: total,
        left_micros: before.budget.left_micros(),
        engines: priced.into_iter().map(|one| one.view).collect(),
    }))
}

/// Ask a prompt now
///
/// One slot per engine of the project that is on, due now and asked at once, after the person agreed to the price.
/// The price is worked out again; a run that would cost more than the amount sent is refused with the new amount.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/visibility/prompts/{promptId}/run",
    operation_id = "runVisibilityNow",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("promptId" = Uuid, Path, description = "The prompt or variant.")
    ),
    request_body = RunNowInput,
    responses(
        (status = 201, description = "The slots added, one per engine.", body = RunNowView),
        (status = 404, description = "The project has no such prompt."),
        (status = 409, description = "The prompt is off, the project is paused, no engine can ask it now, the price rose, or it would pass the monthly ceiling.")
    )
)]
pub(crate) async fn run_visibility_now(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, prompt_id)): Path<(Uuid, Uuid)>,
    Body(input): Body<RunNowInput>,
) -> ApiResult<(StatusCode, Json<RunNowView>)> {
    let before = before(&cx, &caller, id, prompt_id).await?;
    let priced = priced(&cx, &caller, &before).await?;
    let asked: Vec<AskedNow> = priced.iter().filter_map(Priced::asked).collect();
    if asked.is_empty() {
        return Err(Problem::new(409, "nothing_to_ask", NOTHING_TO_ASK).into());
    }
    let total = total_of(&priced, before.judge);
    if total > input.price_micros {
        return Err(price_changed(total, input.price_micros).into());
    }
    if let (false, Some(ceiling)) = (
        before.budget.money_allows(total),
        before.budget.ceiling_micros,
    ) {
        let left = before.budget.left_micros().unwrap_or(0);
        return Err(over_ceiling(total, ceiling, left).into());
    }
    let now = cx.now();
    let txn = cx.txn(&TenantScope::of(&caller)).await?;
    let added = slots::add_now(&txn, cx.ids(), &before.prompt, &asked, now).await?;
    if added.is_empty() {
        // Another request asked these engines a moment ago.
        return Err(Problem::new(409, "nothing_to_ask", NOTHING_TO_ASK).into());
    }
    for slot in &added {
        sampling::queue(&cx, &txn, slot.id, now, now).await?;
    }
    txn.commit().await?;
    let named = named(&before.engines);
    let nothing_yet = Reported::new();
    let slots = added
        .into_iter()
        .map(|row| slot_view(row, &named, &nothing_yet));
    let view = RunNowView {
        total_micros: total,
        slots: slots.collect(),
    };
    Ok((StatusCode::CREATED, Json(view)))
}

/// List the slots of a prompt
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/visibility/prompts/{promptId}/slots",
    operation_id = "listVisibilitySlots",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("promptId" = Uuid, Path, description = "The prompt or variant.")
    ),
    responses(
        (status = 200, description = "The slots, the latest due first.", body = SlotsView),
        (status = 404, description = "The project has no such prompt.")
    )
)]
pub(crate) async fn list_visibility_slots(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, prompt_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<SlotsView>> {
    let opened = open(&cx, &caller, id).await?;
    let prompt = prompt_of(&opened.txn, opened.project, prompt_id).await?;
    prompt.ok_or_else(|| Problem::not_found(NO_SUCH_PROMPT))?;
    let engines = engines_of(&opened.txn, opened.project).await?;
    let rows = slots::of_prompt(&opened.txn, opened.project, prompt_id, MOST_SLOTS).await?;
    let named = named(&engines);
    let answers: Vec<Uuid> = rows.iter().filter_map(|row| row.answer_id).collect();
    let reported = answers::reported_costs(&opened.txn, &answers).await?;
    let slots = rows
        .into_iter()
        .map(|row| slot_view(row, &named, &reported));
    Ok(Json(SlotsView {
        slots: slots.collect(),
    }))
}
