// SPDX-License-Identifier: Apache-2.0
//! What the operations take and answer.

use ever_pinler_catalog_api::{
    Catalog, Cost, Currency, Job, Money, Price, Provider, Rates, Recipe, Tool,
};
use ever_pinler_tool_template::play;
use sea_orm::prelude::Uuid;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};

use crate::budgets::table as budget;
use crate::runs::table as run;
use crate::runs::table::Try;
use crate::search::{cost_of, is_keyless};

/// What somebody looks for.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query, rename_all = "camelCase")]
pub(crate) struct ToolboxSearch {
    /// Words, such as "work email of a person".
    pub(crate) q: Option<String>,
    /// Only this area, such as `people`.
    pub(crate) area: Option<String>,
    /// Only what costs at most this much in US dollars for one call, hit or row.
    pub(crate) most_usd: Option<f64>,
    /// Only what works without a key.
    pub(crate) keyless: Option<bool>,
}

/// The service a tool calls.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxService {
    /// Its name in the catalog.
    id: String,
    /// What people call it.
    title: String,
    /// Its home page.
    home: String,
}

/// One price of a tool. Several are added up.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxPrice {
    /// What is counted: free, call, hit, row, unit, plan or contract.
    per: String,
    /// How much the service takes for one.
    amount: Option<f64>,
    /// What it takes, such as credits.
    unit: Option<String>,
    /// What that costs in US dollars on the cheapest public plan, at the rate of the day when the service sets its prices
    /// in another currency. Nothing when the price or that rate is not known.
    usd: Option<f64>,
    /// What that costs in the currency of the service, when that is not US dollars.
    own: Option<ToolboxMoney>,
    /// That plan.
    plan: Option<String>,
}

/// So much of a currency.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxMoney {
    /// How much.
    amount: f64,
    /// The code of the currency: `EUR` or `GBP`.
    currency: String,
}

impl ToolboxMoney {
    fn of(money: Money) -> Self {
        Self {
            amount: money.amount,
            currency: money.currency.code().to_owned(),
        }
    }
}

/// A tool as a list shows it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxTool {
    /// Its name: the service and the tool.
    id: String,
    /// What people call it.
    title: String,
    /// What it does.
    about: String,
    /// The job it does, so tools of one job can stand in for each other.
    job: Option<String>,
    /// The service.
    service: ToolboxService,
    /// The areas it belongs to.
    areas: Vec<String>,
    /// Whether the workspace needs a key of its own at the service.
    needs_key: bool,
    /// What it costs.
    prices: Vec<ToolboxPrice>,
    /// What one call, hit or row costs at the least in US dollars, when the catalog says it.
    cost_from_usd: Option<f64>,
    /// Whether its results are about persons.
    personal: bool,
    /// What it does outside: read, write or spend.
    effect: String,
    /// A sentence to read before it runs.
    warning: Option<String>,
    /// The day somebody last compared it with the documentation of the service.
    checked: String,
}

/// An example of a tool: what it was given, and what it answered in the shape of its job.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxExample {
    /// What it was given.
    #[schema(value_type = Object)]
    input: Map<String, Value>,
    /// What it answered.
    #[schema(value_type = Object)]
    answer: Value,
}

/// The terms of the service, as far as Pinler read them.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxTerms {
    /// The page of the terms.
    source: String,
    /// The day they were read.
    checked: String,
    /// What else there is to know.
    note: Option<String>,
    /// How many days results may be kept, when the terms say it.
    keep_days: Option<u32>,
}

/// A tool with everything needed to run it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxToolDetails {
    /// The tool.
    #[serde(flatten)]
    tool: ToolboxTool,
    /// What it takes, as a schema.
    #[schema(value_type = Object)]
    input: Value,
    /// What one result holds, as a schema.
    #[schema(value_type = Object)]
    output: Option<Value>,
    /// Whether it gives one result or a list.
    gives: Option<String>,
    /// An example.
    example: Option<ToolboxExample>,
    /// The terms of the service.
    terms: ToolboxTerms,
}

/// A job as a list shows it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxJob {
    /// Its name, such as `person.email.find`.
    id: String,
    /// What people call it.
    title: String,
    /// What it does.
    about: String,
    /// Its area.
    area: String,
    /// Whether it gives one result or a list.
    gives: String,
    /// Whether its results are about persons.
    personal: bool,
    /// How many tools do it.
    tools: usize,
    /// How many of them work without a key.
    keyless_tools: usize,
}

/// A job with the tools that do it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxJobDetails {
    /// The job.
    #[serde(flatten)]
    job: ToolboxJob,
    /// Questions people ask for it.
    asks: Vec<String>,
    /// What every tool of it takes, as a schema.
    #[schema(value_type = Object)]
    input: Value,
    /// What one result holds, as a schema.
    #[schema(value_type = Object)]
    output: Value,
    /// The tools that do it, those without a key and the cheaper first.
    tool_list: Vec<ToolboxTool>,
}

/// What a tool is given.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ToolboxInput {
    /// The values, by the names of its input.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub(crate) input: Map<String, Value>,
}

/// The files of a service a workspace describes, by their path in the layout of the catalog.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ToolboxOwnFiles {
    /// `providers/<service>/provider.yaml`, `providers/<service>/tools/<tool>.yaml` and `examples/<service>/<tool>.json`,
    /// each with its text.
    pub(crate) files: std::collections::BTreeMap<String, String>,
}

/// A recipe: named steps over jobs.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxRecipe {
    /// Its id, such as `lead-list`.
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) about: String,
    /// What it takes, as a schema.
    pub(crate) input: Value,
    /// Its steps: each with its id, title, job or tool, the list it runs over and the values it gives.
    pub(crate) steps: Value,
    /// What its result holds: the rows, what makes a row the same one next time, and what stands beside each row.
    pub(crate) result: Value,
    /// How often it is worth running, when it says: `daily`, `weekly` or `monthly`.
    pub(crate) schedule: Option<Value>,
}

impl ToolboxRecipe {
    pub(crate) fn of(recipe: &Recipe) -> Self {
        Self {
            id: recipe.id.clone(),
            title: recipe.title.clone(),
            about: recipe.about.clone(),
            input: serde_json::to_value(&recipe.input).unwrap_or_default(),
            steps: serde_json::to_value(&recipe.steps).unwrap_or_default(),
            result: serde_json::to_value(&recipe.result).unwrap_or_default(),
            schedule: recipe
                .schedule
                .as_ref()
                .and_then(|schedule| serde_json::to_value(schedule.suggest).ok()),
        }
    }
}

/// A run of a recipe.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxRecipeRun {
    pub(crate) id: Uuid,
    pub(crate) recipe: String,
    pub(crate) input: Value,
    pub(crate) sample: bool,
    /// `working`, `done` or `failed`.
    pub(crate) state: String,
    /// The number of the step it is at, from 0.
    pub(crate) step: i32,
    /// Its rows, once it is done.
    pub(crate) result: Option<Value>,
    /// The runs of tools it made, in order; each is read with get_tool_run.
    pub(crate) runs: Value,
    pub(crate) calls: i32,
    pub(crate) cost_usd: f64,
    /// The highest price of its plan.
    pub(crate) most_usd: Option<f64>,
    /// What a person should know: steps that found nothing, failed or were left out.
    pub(crate) notes: Value,
    /// Why it failed.
    pub(crate) error: Option<String>,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) started_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment::option")]
    pub(crate) finished_at: Option<OffsetDateTime>,
}

impl From<crate::recipes::table::Model> for ToolboxRecipeRun {
    fn from(run: crate::recipes::table::Model) -> Self {
        Self {
            id: run.id,
            recipe: run.recipe,
            input: run.input,
            sample: run.sample,
            state: run.state,
            step: run.step,
            result: run.result,
            runs: run.runs,
            calls: run.calls,
            cost_usd: run.cost_usd,
            most_usd: run.most_usd,
            notes: run.notes,
            error: run.error,
            started_at: run.started_at,
            finished_at: run.finished_at,
        }
    }
}

/// What a plan is asked for.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ToolboxRecipePlanAsked {
    /// The input, checked when it is given.
    pub(crate) input: Option<Map<String, Value>>,
    /// A first run over a few items of each list only.
    #[serde(default)]
    pub(crate) sample: bool,
}

/// The plan of a recipe, before anything runs.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxRecipePlan {
    pub(crate) recipe: String,
    /// Whether it plans a first run over a few items.
    pub(crate) sample: bool,
    pub(crate) steps: Vec<ToolboxRecipeStep>,
    /// The most calls of the whole chain.
    pub(crate) calls: u32,
    /// The highest price of the whole chain in US dollars, when the price of every step is known.
    pub(crate) most_usd: Option<f64>,
    /// Whether every step that must run has a tool.
    pub(crate) can_run: bool,
}

/// One step of a plan.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxRecipeStep {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) job: Option<String>,
    /// The tool it would ask first; none when no tool does its job.
    pub(crate) tool: Option<String>,
    /// Whether that tool needs a key of the workspace.
    pub(crate) needs_key: bool,
    /// Whether it runs once for each item of a list.
    pub(crate) each: bool,
    /// The most calls it makes.
    pub(crate) calls: u32,
    /// Its highest price in US dollars, when the price of its tool is known.
    pub(crate) most_usd: Option<f64>,
    /// Whether a failure of it lets the recipe go on.
    pub(crate) optional: bool,
}

/// An OpenAPI document to draft the files of a service from.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ToolboxOpenApi {
    /// The text of the document, JSON or YAML, at most 2 MB.
    pub(crate) openapi: String,
    /// The address the calls go to, when the document names none or another.
    pub(crate) origin: Option<String>,
    /// The areas of the catalog the service belongs to.
    #[schema(min_items = 1)]
    pub(crate) areas: Vec<String>,
}

/// The files drafted from a document, not kept.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxOwnDraft {
    /// The files, by their path.
    pub(crate) files: std::collections::BTreeMap<String, String>,
    /// What was not taken from the document, one sentence each.
    pub(crate) left: Vec<String>,
}

/// A service a workspace describes, with its tools.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxOwnService {
    /// Its id, which starts the id of each of its tools.
    pub(crate) service: String,
    /// The ids of its tools.
    pub(crate) tools: Vec<String>,
    /// Its files, by their path.
    pub(crate) files: std::collections::BTreeMap<String, String>,
    /// When they were written.
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) changed_at: OffsetDateTime,
}

/// The form of the file of a run.
#[derive(Debug, Default, Deserialize, IntoParams)]
#[serde(rename_all = "camelCase")]
#[into_params(parameter_in = Query)]
pub(crate) struct ToolboxFileForm {
    /// `json`, as the result is kept, or `csv`. `json` when left out.
    #[param(pattern = "^(json|csv)$")]
    pub(crate) form: Option<String>,
}

/// The budgets of a workspace and what it spent.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxBudget {
    /// The budget of the workspace first, then those of its keys.
    pub(crate) limits: Vec<ToolboxLimit>,
    /// What the runs of the workspace cost since midnight, in UTC.
    pub(crate) spent_today_usd: f64,
    /// What the runs of the workspace cost since the first of the month, in UTC.
    pub(crate) spent_this_month_usd: f64,
}

/// The most one holder may spend.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxLimit {
    /// `workspace`, or `key:<id>` for one integration key.
    holder: String,
    /// The most in US dollars in a day.
    day_usd: Option<f64>,
    /// The most in US dollars in a month.
    month_usd: Option<f64>,
    /// When it was set.
    #[serde(with = "ever_pinler_core::moment")]
    changed_at: OffsetDateTime,
}

impl From<budget::Model> for ToolboxLimit {
    fn from(budget: budget::Model) -> Self {
        Self {
            holder: budget.holder,
            day_usd: budget.day_usd,
            month_usd: budget.month_usd,
            changed_at: budget.changed_at,
        }
    }
}

/// A budget to set. Both limits left out take it away.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ToolboxBudgetChange {
    /// The integration key it holds for; left out, the whole workspace.
    #[serde(default)]
    pub(crate) key: Option<Uuid>,
    /// The most in US dollars in a day.
    #[serde(default)]
    pub(crate) day_usd: Option<f64>,
    /// The most in US dollars in a month.
    #[serde(default)]
    pub(crate) month_usd: Option<f64>,
}

/// What a job is given, and how its tools are chosen.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ToolboxJobInput {
    /// The values, by the names of the job's input.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub(crate) input: Map<String, Value>,
    /// The tools to ask, in this order. Left out: every tool of the job that can run, the cheapest for this input first.
    #[serde(default)]
    pub(crate) tools: Vec<String>,
    /// The most the run may cost in all, in US dollars. A tool whose price is not known is then left out.
    #[serde(default)]
    pub(crate) most_usd: Option<f64>,
}

/// An amount the service counts.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxAmount {
    /// How many.
    amount: f64,
    /// Of what, such as credits.
    unit: String,
}

/// The most a run can cost, before it starts.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxPriced {
    /// In US dollars, when the catalog says it, at the rate of the day for a service that sets its prices in another
    /// currency.
    most_usd: Option<f64>,
    /// In the currency of the service, when that is not US dollars.
    most_own: Vec<ToolboxMoney>,
    /// In what the service counts.
    most: Vec<ToolboxAmount>,
    /// Whether the run is long work that goes on in the background.
    waits: bool,
    /// The longest it may take, in seconds.
    longest_seconds: u64,
}

impl ToolboxPriced {
    pub(crate) fn new(most: &Cost, waits: bool, longest_seconds: u64) -> Self {
        let amounts = most.amounts.iter().map(|amount| ToolboxAmount {
            amount: amount.amount,
            unit: amount.unit.clone(),
        });
        Self {
            most_usd: most.usd,
            most_own: most.own.iter().copied().map(ToolboxMoney::of).collect(),
            most: amounts.collect(),
            waits,
            longest_seconds,
        }
    }
}

fn word_of(value: impl Serialize) -> String {
    let value = serde_json::to_value(value).unwrap_or_default();
    value.as_str().unwrap_or_default().to_owned()
}

fn price_of(price: &Price, rates: &Rates) -> ToolboxPrice {
    let money = price.money();
    let own = money.filter(|money| money.currency != Currency::Usd);
    ToolboxPrice {
        per: word_of(price.per),
        amount: price.amount,
        unit: price.unit.clone(),
        usd: money.and_then(|money| rates.in_usd(money)),
        own: own.map(ToolboxMoney::of),
        plan: price.plan.clone(),
    }
}

fn service_of(provider: Option<&Provider>, tool: &Tool) -> ToolboxService {
    ToolboxService {
        id: tool.provider().to_owned(),
        title: provider.map_or_default(|provider| provider.title.clone()),
        home: provider.map_or_default(|provider| provider.home.clone()),
    }
}

impl ToolboxTool {
    pub(crate) fn of(catalog: &Catalog, tool: &Tool, rates: &Rates) -> Self {
        let provider = catalog.provider_of(tool);
        let job = catalog.job_of(tool);
        let mut areas = provider.map_or_default(|provider| provider.areas.clone());
        let area = job
            .as_ref()
            .map(|job| job.area.clone())
            .filter(|area| !area.is_empty());
        areas.extend(area.filter(|area| !areas.contains(area)));
        Self {
            id: tool.id.clone(),
            title: tool.title.clone(),
            about: tool.about.clone(),
            job: tool.does.clone(),
            service: service_of(provider, tool),
            areas,
            needs_key: !provider.is_some_and(is_keyless),
            prices: tool
                .price
                .iter()
                .map(|price| price_of(price, rates))
                .collect(),
            cost_from_usd: cost_of(tool, rates),
            personal: tool.personal,
            effect: word_of(tool.effect),
            warning: tool.warning.clone(),
            checked: String::from(tool.checked),
        }
    }
}

impl ToolboxToolDetails {
    pub(crate) fn of(catalog: &Catalog, tool: &Tool, rates: &Rates) -> Self {
        let provider = catalog.provider_of(tool);
        let job = catalog.job_of(tool);
        let example = provider
            .zip(tool.example.as_ref())
            .and_then(|(provider, file)| {
                let example = catalog.examples.get(file)?;
                let played = play(provider, tool, job.as_deref(), example);
                let answer = played.job?;
                let input = example.input.clone();
                Some(ToolboxExample { input, answer })
            });
        let terms = provider.map(|provider| &provider.terms);
        let terms = ToolboxTerms {
            source: terms.map_or_default(|terms| terms.source.clone()),
            checked: terms.map_or_default(|terms| String::from(terms.checked)),
            note: terms.and_then(|terms| terms.note.clone()),
            keep_days: terms.and_then(|terms| terms.keep_days),
        };
        Self {
            tool: ToolboxTool::of(catalog, tool, rates),
            input: serde_json::to_value(&tool.input).unwrap_or_default(),
            output: job
                .as_ref()
                .and_then(|job| serde_json::to_value(&job.output).ok()),
            gives: job.as_ref().map(|job| word_of(job.gives)),
            example,
            terms,
        }
    }
}

impl ToolboxJob {
    pub(crate) fn of(catalog: &Catalog, job: &Job) -> Self {
        let tools: Vec<&Tool> = catalog.tools_for(&job.id).collect();
        let keyless = tools
            .iter()
            .filter(|tool| catalog.provider_of(tool).is_some_and(is_keyless));
        Self {
            id: job.id.clone(),
            title: job.title.clone(),
            about: job.about.clone(),
            area: job.area.clone(),
            gives: word_of(job.gives),
            personal: job.personal,
            tools: tools.len(),
            keyless_tools: keyless.count(),
        }
    }
}

impl ToolboxJobDetails {
    pub(crate) fn of(catalog: &Catalog, job: &Job, tools: Vec<ToolboxTool>) -> Self {
        Self {
            job: ToolboxJob::of(catalog, job),
            asks: job.asks.clone(),
            input: serde_json::to_value(&job.input).unwrap_or_default(),
            output: serde_json::to_value(&job.output).unwrap_or_default(),
            tool_list: tools,
        }
    }
}

/// Why a run failed.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxRunError {
    /// A stable code, such as `key_refused` or `busy`.
    code: String,
    /// What a person reads.
    message: String,
}

/// A run of a tool.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxRun {
    /// Its id.
    id: Uuid,
    /// The tool.
    tool: String,
    /// The job it did.
    job: Option<String>,
    /// The service it called.
    service: String,
    /// Whose key it used: `none` or `own`.
    key: String,
    /// `working`, `found`, `nothing` or `failed`. Nothing found is no failure.
    state: String,
    /// What it was given.
    #[schema(value_type = Object)]
    input: Value,
    /// The normal answer of the job: one result, or the list of them.
    #[schema(value_type = Object)]
    result: Option<Value>,
    /// How many rows the page has, for a list.
    rows: Option<i64>,
    /// How many there are in all, where the service says so.
    #[schema(value_type = Object)]
    total: Option<Value>,
    /// Where the next page starts, when there is one.
    #[schema(value_type = Object)]
    next: Option<Value>,
    /// What the service sent, only for a run with the workspace's own key.
    #[schema(value_type = Object)]
    raw: Option<Value>,
    /// What it cost in US dollars, as far as known.
    cost_usd: Option<f64>,
    /// What the service counted, as `{ amount, unit }`, and the money it took in its own currency when that is not US
    /// dollars, with the code of the currency as the unit, such as `EUR`.
    #[schema(value_type = Vec<Object>)]
    cost: Value,
    /// How many calls went out.
    calls: i32,
    /// Why it failed.
    error: Option<ToolboxRunError>,
    /// Whether its results are about persons.
    personal: bool,
    /// When it started.
    #[serde(with = "ever_pinler_core::moment")]
    started_at: OffsetDateTime,
    /// When it ended.
    #[serde(with = "ever_pinler_core::moment::option")]
    finished_at: Option<OffsetDateTime>,
    /// When it is erased.
    #[serde(with = "ever_pinler_core::moment")]
    keep_until: OffsetDateTime,
    /// For a run of a job: the tools it left before this one, each with why and what it cost.
    tried: Vec<Try>,
    /// For a run of a job: the tools it still asks after a miss, in order.
    next_tools: Vec<String>,
    /// The fields of the input that the tool does not take, so they were not applied.
    left_out: Vec<String>,
    /// The most the run may cost in all, in US dollars.
    most_usd: Option<f64>,
}

impl From<run::Model> for ToolboxRun {
    fn from(run: run::Model) -> Self {
        let error = run.error_code.map(|code| ToolboxRunError {
            code,
            message: run.error.unwrap_or_default(),
        });
        Self {
            id: run.id,
            tool: run.tool,
            job: run.job,
            service: run.service,
            key: run.key,
            state: run.state,
            input: run.input,
            result: run.result,
            rows: run.rows,
            total: run.total,
            next: run.next,
            raw: run.raw,
            cost_usd: run.cost_usd,
            cost: run.cost,
            calls: run.calls,
            error,
            personal: run.personal,
            started_at: run.started_at,
            finished_at: run.finished_at,
            keep_until: run.keep_until,
            tried: serde_json::from_value(run.tried).unwrap_or_default(),
            next_tools: serde_json::from_value(run.next_tools).unwrap_or_default(),
            left_out: serde_json::from_value(run.left_out).unwrap_or_default(),
            most_usd: run.most_usd,
        }
    }
}

/// Whether people search is on in the workspace, why, and each time an owner changed it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxPeopleSearch {
    /// Whether tools and jobs about persons may run. Off until an owner turns it on.
    pub(crate) on: bool,
    /// What it is for, in the words of the owner who turned it on.
    pub(crate) purpose: Option<String>,
    /// The changes, the latest first, at most 50.
    pub(crate) changes: Vec<ToolboxPeopleChange>,
}

/// One time an owner turned people search on or off.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxPeopleChange {
    /// Whether it was turned on.
    pub(crate) on: bool,
    /// The purpose named then.
    pub(crate) purpose: Option<String>,
    /// Who changed it, in the words of the history of runs, such as `person:<id>`.
    pub(crate) changed_by: String,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) changed_at: OffsetDateTime,
}

impl From<crate::people::table::Model> for ToolboxPeopleChange {
    fn from(change: crate::people::table::Model) -> Self {
        Self {
            on: change.turned_on,
            purpose: change.purpose,
            changed_by: change.changed_by,
            changed_at: change.changed_at,
        }
    }
}

/// People search turned on with its purpose, or off.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ToolboxPeopleSearchChange {
    /// On or off.
    pub(crate) on: bool,
    /// What people search is for, in a sentence of 10 to 500 characters. Needed to turn it on.
    #[serde(default)]
    pub(crate) purpose: Option<String>,
}

/// A workspace's connection to a service, and what connecting it takes.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxConnection {
    /// The id of the service.
    pub(crate) service: String,
    /// What people call it.
    pub(crate) title: String,
    /// Whether the workspace connected it.
    pub(crate) connected: bool,
    /// Whether its tools can run for the workspace now.
    pub(crate) can_run: bool,
    /// What a person fills in, with the values kept. A key has no value: it shows only whether one is kept.
    pub(crate) fields: Vec<ToolboxConnectionField>,
    /// Who saved it last, in the words of the history of runs.
    pub(crate) changed_by: Option<String>,
    #[serde(with = "ever_pinler_core::moment::option")]
    pub(crate) changed_at: Option<OffsetDateTime>,
}

/// One field of a connection.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxConnectionField {
    /// Its id, the name it is given under.
    pub(crate) id: String,
    /// What the form calls it.
    pub(crate) label: String,
    /// Whether it holds a key.
    pub(crate) secret: bool,
    /// Whether it may stay empty.
    pub(crate) optional: bool,
    /// `origin` for the address of a server the person runs, `email` for a mail address.
    pub(crate) format: Option<String>,
    /// Where to find it.
    pub(crate) help: Option<String>,
    /// The values it can have.
    pub(crate) options: Vec<String>,
    /// The value kept. Never a key.
    pub(crate) value: Option<String>,
    /// For a key: whether one is kept, sealed. The key itself is never shown.
    pub(crate) kept: bool,
}

/// What the check of a connection found.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolboxConnectionCheck {
    /// The id of the service.
    pub(crate) service: String,
    /// Whether the service was asked. It is not when the catalog names no call to check it with, or when that call would
    /// be long work.
    pub(crate) checked: bool,
    /// Whether the service answered with the connection. A call that found nothing counts: the service took it.
    pub(crate) ok: bool,
    /// What a person reads.
    pub(crate) message: String,
    /// The tool the check asked, when the catalog names one.
    pub(crate) tool: Option<String>,
    /// The run of that tool, kept in the history like any other, with what it cost.
    pub(crate) run: Option<ToolboxRun>,
}

/// The fields of a connection to save. A field left out is empty, apart from a key: one left out stays as it was kept,
/// and `null` takes it away.
#[derive(Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ToolboxConnectionChange {
    /// The values, by the ids of the fields.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub(crate) fields: Map<String, Value>,
}

/// Shows the names of the fields only, as some of them hold keys.
impl std::fmt::Debug for ToolboxConnectionChange {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names = self.fields.keys();
        formatter
            .debug_struct("ToolboxConnectionChange")
            .field("fields", &names.collect::<Vec<_>>())
            .finish()
    }
}
