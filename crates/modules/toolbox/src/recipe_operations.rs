// SPDX-License-Identifier: Apache-2.0
//! Recipes: named steps over jobs. Before anything runs, a recipe shows its plan: each step with the tool it would ask,
//! how many calls it makes at most, and the highest price of the whole chain.

use axum::Json;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_catalog_api::{Catalog, Field, Named, Rates, Recipe, Step, Tool};
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body, Paging, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_toolbox_api::people_search_off;

use sea_orm::prelude::Uuid;
use serde_json::{Map, Value, json};

use crate::budgets;
use crate::connections::{self, Connected};
use crate::job_start::{Place, Services};
use crate::library::Library;
use crate::operations::{runner_for, unchecked_request};
use crate::people;
use crate::rates;
use crate::recipes;
use crate::runs::starter_of;
use crate::search::cost_of;
use crate::views::{
    ToolboxRecipe, ToolboxRecipePlan, ToolboxRecipePlanAsked, ToolboxRecipeRun, ToolboxRecipeStep,
};

const NO_RECIPE: &str = "Recipe was not found.";
const NO_RECIPE_RUN: &str = "Run of the recipe was not found.";
const CHECK_INPUT: &str = "Check the input of the recipe.";
/// The most items a step that runs once per item takes, where the recipe names no number.
pub(crate) const MOST_ITEMS: u32 = 100;
/// The items a sample takes in each such step.
pub(crate) const SAMPLE_ITEMS: u32 = 5;

pub(crate) fn list_recipes_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_recipes"))
        .no_outside_text()
        .description("List the recipes: named steps over jobs, such as a lead list or a watch of signals, with their input.")
        .hints(ToolHints::reads())
}

pub(crate) fn describe_recipe_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("describe_recipe"))
        .no_outside_text()
        .description("Read one recipe: its input, its steps with their jobs, what its result holds and how often it is worth running.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "recipe")
}

pub(crate) fn plan_recipe_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("plan_recipe"))
        .description("Show the plan of a recipe before it runs: the tool each step would ask, how many calls it makes at most and the highest price of the whole chain. Calls nobody. `sample` plans a first run over a few items only.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "recipe")
}

pub(crate) fn run_recipe_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("run_recipe"))
        .description("Run a recipe in the background, within the highest price of its plan and the budget of the workspace. Start with `sample: true` to see a few rows first. Read the run with get_recipe_run.")
        .hints(hints)
        .rename(Member::path("id"), "recipe")
        .priced_by(ToolName::from_static("plan_recipe"))
}

pub(crate) fn get_recipe_run_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_recipe_run"))
        .description("Read one run of a recipe: where it stands, its rows when it is done, what it cost, the runs of tools it made and what a person should know.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "recipeRunId")
}

pub(crate) fn list_recipe_runs_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_recipe_runs"))
        .description("List the runs of recipes of the workspace, the newest first.")
        .hints(ToolHints::reads())
}

/// Run a recipe
#[utoipa::path(
    post,
    path = "/v1/toolbox/recipes/{id}/runs",
    operation_id = "runRecipe",
    params(("id" = String, Path, description = "The recipe.")),
    request_body = ToolboxRecipePlanAsked,
    responses((status = 202, description = "The run, going on in the background.", body = ToolboxRecipeRun))
)]
pub(crate) async fn run_recipe(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<String>,
    Body(asked): Body<ToolboxRecipePlanAsked>,
) -> ApiResult<(StatusCode, Json<ToolboxRecipeRun>)> {
    let scope = caller.scope();
    let library = Library::for_scope(&cx, &scope).await?;
    let catalog = &library.catalog;
    let recipe = catalog.recipes.get(&id);
    let recipe = recipe.ok_or_else(|| Problem::not_found(NO_RECIPE))?;
    let input = recipe.input.with_defaults(asked.input.unwrap_or_default());
    let problems = recipe.input.problems(&input);
    if !problems.is_empty() {
        return Err(Problem::invalid(CHECK_INPUT, problems).into());
    }
    if people::needs_people(catalog, recipe) && !people::is_on(&cx, &scope).await? {
        return Err(people_search_off().into());
    }
    let rates = rates::today(&cx).await;
    let connected = connections::of_scope(&cx, &scope).await?;
    let place = (&scope, &caller.0.workspace);
    let services = (catalog, &connected, &rates);
    let plan = plan_of(&cx, place, services, (recipe, &input, asked.sample)).await;
    if !plan.can_run {
        let sentence = "A step of this recipe has no tool that can run yet: connect a service that does its job.";
        return Err(Problem::conflict("cannot_run", sentence).into());
    }
    let now = cx.now();
    let started_by = starter_of(&caller.0);
    let id = cx.ids().next();
    let run = recipes::begun(
        id,
        recipe,
        input,
        asked.sample,
        plan.most_usd,
        started_by,
        now,
    );
    let txn = cx.txn(&scope).await?;
    let asked = budgets::Asked::new(&run.started_by, plan.most_usd);
    budgets::check(&txn, &asked, now).await??;
    let run = recipes::add(&txn, run).await?;
    cx.jobs().add(&txn, recipes::to_run(&run, now)).await?;
    cx.jobs().add(&txn, recipes::to_erase(&run)).await?;
    txn.commit().await?;
    Ok((StatusCode::ACCEPTED, Json(run.into())))
}

/// Read one run of a recipe
#[utoipa::path(
    get,
    path = "/v1/toolbox/recipe-runs/{id}",
    operation_id = "getRecipeRun",
    params(("id" = Uuid, Path, description = "The run of the recipe.")),
    responses((status = 200, description = "The run.", body = ToolboxRecipeRun))
)]
pub(crate) async fn get_recipe_run(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ToolboxRecipeRun>> {
    let txn = cx.txn(&caller.scope()).await?;
    let run = recipes::find(&txn, id).await?;
    txn.rollback().await?;
    let run = run.ok_or_else(|| Problem::not_found(NO_RECIPE_RUN))?;
    Ok(Json(run.into()))
}

/// List the runs of recipes
#[utoipa::path(
    get,
    path = "/v1/toolbox/recipe-runs",
    operation_id = "listRecipeRuns",
    params(Paging),
    responses((status = 200, description = "The runs, the newest first.", body = Vec<ToolboxRecipeRun>))
)]
pub(crate) async fn list_recipe_runs(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Query(page): Query<Paging>,
) -> ApiResult<Json<Vec<ToolboxRecipeRun>>> {
    let txn = cx.txn(&caller.scope()).await?;
    let runs = recipes::list(&txn, page.limit(), page.offset()).await?;
    txn.rollback().await?;
    Ok(Json(runs.into_iter().map(Into::into).collect()))
}

/// List the recipes
#[utoipa::path(
    get,
    path = "/v1/toolbox/recipes",
    operation_id = "listRecipes",
    responses((status = 200, description = "The recipes, by their id.", body = Vec<ToolboxRecipe>))
)]
pub(crate) async fn list_recipes(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
) -> ApiResult<Json<Vec<ToolboxRecipe>>> {
    let library = Library::for_scope(&cx, &caller.scope()).await?;
    let recipes = library.catalog.recipes.values().map(ToolboxRecipe::of);
    Ok(Json(recipes.collect()))
}

/// Read one recipe
#[utoipa::path(
    get,
    path = "/v1/toolbox/recipes/{id}",
    operation_id = "describeRecipe",
    params(("id" = String, Path, description = "The recipe, such as `lead-list`.")),
    responses((status = 200, description = "The recipe.", body = ToolboxRecipe))
)]
pub(crate) async fn describe_recipe(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<String>,
) -> ApiResult<Json<ToolboxRecipe>> {
    let library = Library::for_scope(&cx, &caller.scope()).await?;
    let recipe = library.catalog.recipes.get(&id);
    let recipe = recipe.ok_or_else(|| Problem::not_found(NO_RECIPE))?;
    Ok(Json(ToolboxRecipe::of(recipe)))
}

/// Plan a recipe
#[utoipa::path(
    post,
    path = "/v1/toolbox/recipes/{id}/plan",
    operation_id = "planRecipe",
    params(("id" = String, Path, description = "The recipe.")),
    request_body = ToolboxRecipePlanAsked,
    responses((status = 200, description = "The plan; nothing was called.", body = ToolboxRecipePlan))
)]
pub(crate) async fn plan_recipe(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<String>,
    Body(asked): Body<ToolboxRecipePlanAsked>,
) -> ApiResult<Json<ToolboxRecipePlan>> {
    let scope = caller.scope();
    let library = Library::for_scope(&cx, &scope).await?;
    let catalog = &library.catalog;
    let recipe = catalog.recipes.get(&id);
    let recipe = recipe.ok_or_else(|| Problem::not_found(NO_RECIPE))?;
    let is_given = asked.input.is_some();
    let input = recipe.input.with_defaults(asked.input.unwrap_or_default());
    let problems = recipe.input.problems(&input);
    if is_given && !problems.is_empty() {
        return Err(Problem::invalid(CHECK_INPUT, problems).into());
    }
    let rates = rates::today(&cx).await;
    let connected = connections::of_scope(&cx, &scope).await?;
    let place = (&scope, &caller.0.workspace);
    let services = (catalog, &connected, &rates);
    let plan = plan_of(&cx, place, services, (recipe, &input, asked.sample)).await;
    Ok(Json(plan))
}

/// The plan of a recipe: a tool and a number of calls for each step, and the highest price where every price is known.
/// A tool counts as one that runs when it needs no key, and its service no connection the workspace has not made.
async fn plan_of(
    cx: &ModuleContext,
    place: Place<'_>,
    services: Services<'_, '_>,
    (recipe, input, sample): (&Recipe, &Map<String, Value>, bool),
) -> ToolboxRecipePlan {
    let mut steps = Vec::new();
    for step in &recipe.steps {
        steps.push(step_of(cx, place, services, (step, input, sample)).await);
    }
    let calls = steps.iter().map(|step| step.calls).sum();
    let prices: Option<Vec<f64>> = steps.iter().map(|step| step.most_usd).collect();
    let can_run = steps
        .iter()
        .all(|step| (step.tool.is_some() && !step.needs_key) || step.optional);
    ToolboxRecipePlan {
        recipe: recipe.id.clone(),
        sample,
        steps,
        calls,
        most_usd: prices.map(|prices| prices.iter().sum()),
        can_run,
    }
}

async fn step_of(
    cx: &ModuleContext,
    place: Place<'_>,
    services: Services<'_, '_>,
    (step, input, sample): (&Step, &Map<String, Value>, bool),
) -> ToolboxRecipeStep {
    let (catalog, connected, rates) = services;
    let library = (catalog, connected);
    let mut asked = asked_for(library, step);
    if asked.is_empty() {
        asked.extend(tool_for(library, step, rates));
    }
    let known = recipes::input_of(step, &json!({ "input": input }), &Value::Null);
    let mut prices = Vec::new();
    for tool in asked {
        let most = planned_price(cx, place, services, (tool, step, &known)).await;
        prices.push((tool, most));
    }
    let first = prices.iter().min_by(|one, other| {
        let price = |most: Option<f64>| most.unwrap_or(f64::INFINITY);
        let by_price = price(one.1).total_cmp(&price(other.1));
        by_price.then_with(|| one.0.id.cmp(&other.0.id))
    });
    let tool = first.map(|(tool, _)| *tool);
    let items = step.most.unwrap_or(MOST_ITEMS);
    let calls = match (step.each.is_some(), sample) {
        (false, _) => 1,
        (true, false) => items,
        (true, true) => items.min(SAMPLE_ITEMS),
    };
    let needs_key = tool.is_some_and(|tool| !runs(library, tool));
    let each: Option<f64> = prices.iter().map(|(_, most)| *most).sum();
    let most_usd = each
        .filter(|_| !prices.is_empty())
        .map(|usd| usd * f64::from(calls));
    ToolboxRecipeStep {
        id: step.id.clone(),
        title: step.title.clone(),
        job: step.job.clone(),
        tool: tool.map(|tool| tool.id.clone()),
        needs_key,
        each: step.each.is_some(),
        calls,
        most_usd,
        optional: step.optional,
    }
}

/// The most one call of a step can cost, as far as its input is known before the recipe runs. A price that depends on what
/// an earlier step gives is not known.
async fn planned_price(
    cx: &ModuleContext,
    (scope, workspace): Place<'_>,
    (catalog, connected, rates): Services<'_, '_>,
    (tool, step, known): (&Tool, &Step, &Map<String, Value>),
) -> Option<f64> {
    let mut tool = tool.clone();
    let is_open = |name: &str| step.with.contains(name) && !known.contains_key(name);
    let fields = tool.input.properties.iter().map(|(name, field)| {
        let default = field.default.clone().filter(|_| !is_open(name));
        let field = Field {
            default,
            ..field.clone()
        };
        (name.to_owned(), field)
    });
    let fields: Named<Field> = fields.collect();
    tool.input.properties = fields;
    let input = tool.input.with_defaults(tool.input.only_known(known));
    let request = unchecked_request((catalog, connected), &tool, input, rates)?;
    let runner = runner_for(cx, scope, &tool).await.ok()?;
    let priced = runner.price(&cx.call(workspace), request).await.ok()?;
    priced.most.usd
}

/// Every tool a call of a step may ask in turn: the tool it names, or for its job each tool without a key, as the next
/// one is asked after a miss.
fn asked_for<'a>(library: (&'a Catalog, &Connected), step: &'a Step) -> Vec<&'a Tool> {
    let (catalog, _) = library;
    if let Some(named) = &step.tool {
        return catalog.tools.get(named).into_iter().collect();
    }
    let job = step.job.as_deref().unwrap_or_default();
    let can_run = |tool: &&Tool| runs(library, tool);
    catalog.tools_for(job).filter(can_run).collect()
}

/// Whether the workspace can run the tool now: without a key, and connected where its service needs it.
fn runs((catalog, connected): (&Catalog, &Connected), tool: &Tool) -> bool {
    catalog
        .provider_of(tool)
        .is_some_and(|provider| connected.can_run(provider))
}

/// The tool a step names, or for its job the one a plan shows when none runs yet: the cheapest, then by name.
fn tool_for<'a>(
    library: (&'a Catalog, &Connected),
    step: &'a Step,
    rates: &Rates,
) -> Option<&'a Tool> {
    let (catalog, _) = library;
    if let Some(named) = &step.tool {
        return catalog.tools.get(named);
    }
    let job = step.job.as_deref()?;
    let order = |tool: &&Tool| {
        let price = cost_of(tool, rates).unwrap_or(f64::INFINITY);
        (!runs(library, tool), price)
    };
    catalog.tools_for(job).min_by(|one, other| {
        let (first, second) = (order(one), order(other));
        first
            .0
            .cmp(&second.0)
            .then_with(|| first.1.total_cmp(&second.1))
            .then_with(|| one.id.cmp(&other.id))
    })
}
