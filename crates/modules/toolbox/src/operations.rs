// SPDX-License-Identifier: Apache-2.0
//! The operations: finding, describing and pricing tools and jobs, and the tools agents get of them.

use std::borrow::Cow;
use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_catalog_api::{Catalog, Place, Rates, Runs, Tool};
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::name::{PartId, ToolName};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{
    ApiResult, Body, ModuleRouter, OperationPolicy, Paging, Path, Query, routes,
};
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_tool_runner_api::{RunRequest, ToolRunner};
use ever_pinler_toolbox_api::job_not_found;
use ever_pinler_workspaces_api::KeyScope;
use serde_json::{Map, Value};

use crate::connections::{self, Connected};
use crate::library::Library;
use crate::rates;
use crate::search::Asked;
use crate::views::{
    ToolboxInput, ToolboxJob, ToolboxJobDetails, ToolboxPriced, ToolboxSearch, ToolboxTool,
    ToolboxToolDetails,
};
use crate::{
    budget_operations, connection_operations, own_operations, people_operations, recipe_operations,
    run_operations,
};

const NO_TOOL: &str = "Tool was not found.";
const CHECK_INPUT: &str = "Check the input of the tool.";
const BUDGET_IN_DEMO: &str = "The demo keeps its settings. Open your own workspace to change them.";

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    let reads = AccessRule::signed_in()
        .integration(KeyScope::Read.name())
        .browser_too();
    let runs = AccessRule::signed_in()
        .integration(KeyScope::Research.name())
        .not_in_demo(run_operations::NOT_IN_DEMO)
        .browser_too();
    let owners = AccessRule::owners()
        .not_in_demo(BUDGET_IN_DEMO)
        .browser_too();
    let router = ModuleRouter::new()
        .route(
            routes!(find_tools),
            OperationPolicy::new(reads.clone(), find_tools_tool()),
        )
        .route(
            routes!(describe_tool),
            OperationPolicy::new(reads.clone(), describe_tool_tool()),
        )
        .route(
            routes!(price_tool),
            OperationPolicy::new(reads.clone(), price_tool_tool()),
        )
        .route(
            routes!(find_jobs),
            OperationPolicy::new(reads.clone(), find_jobs_tool()),
        )
        .route(
            routes!(describe_job),
            OperationPolicy::new(reads.clone(), describe_job_tool()),
        )
        .route(
            routes!(run_operations::run_tool),
            OperationPolicy::new(runs.clone(), run_operations::run_tool_tool()),
        )
        .route(
            routes!(run_operations::run_job),
            OperationPolicy::new(runs.clone(), run_operations::run_job_tool()),
        )
        .route(
            routes!(run_operations::list_tool_runs),
            OperationPolicy::new(reads.clone(), run_operations::list_runs_tool()),
        )
        .route(
            routes!(run_operations::get_tool_run),
            OperationPolicy::new(reads.clone(), run_operations::get_run_tool()),
        )
        .route(
            routes!(run_operations::get_tool_run_file),
            OperationPolicy::new(reads.clone(), run_operations::run_file_policy()),
        )
        .route(
            routes!(recipe_operations::run_recipe),
            OperationPolicy::new(runs.clone(), recipe_operations::run_recipe_tool()),
        )
        .route(
            routes!(connection_operations::check_connection),
            OperationPolicy::new(runs, connection_operations::check_connection_tool()),
        )
        .route(
            routes!(recipe_operations::get_recipe_run),
            OperationPolicy::new(reads.clone(), recipe_operations::get_recipe_run_tool()),
        )
        .route(
            routes!(recipe_operations::list_recipe_runs),
            OperationPolicy::new(reads.clone(), recipe_operations::list_recipe_runs_tool()),
        )
        .route(
            routes!(recipe_operations::list_recipes),
            OperationPolicy::new(reads.clone(), recipe_operations::list_recipes_tool()),
        )
        .route(
            routes!(recipe_operations::describe_recipe),
            OperationPolicy::new(reads.clone(), recipe_operations::describe_recipe_tool()),
        )
        .route(
            routes!(recipe_operations::plan_recipe),
            OperationPolicy::new(reads.clone(), recipe_operations::plan_recipe_tool()),
        );
    settings(router, &reads, &owners)
}

/// The routes of what a workspace sets: its own tools, its budget, people search and its connections.
fn settings(
    router: ModuleRouter<ModuleContext>,
    reads: &AccessRule,
    owners: &AccessRule,
) -> ModuleRouter<ModuleContext> {
    router
        .route(
            routes!(own_operations::list_own_tools),
            OperationPolicy::new(reads.clone(), own_operations::list_own_tool()),
        )
        .route(
            routes!(own_operations::draft_own_tools),
            OperationPolicy::new(owners.clone(), own_operations::draft_own_tool()),
        )
        .route(
            routes!(own_operations::set_own_tools),
            OperationPolicy::new(owners.clone(), own_operations::set_own_tool()),
        )
        .route(
            routes!(own_operations::remove_own_tools),
            OperationPolicy::new(owners.clone(), own_operations::remove_own_tool()),
        )
        .route(
            routes!(budget_operations::get_budget),
            OperationPolicy::new(reads.clone(), budget_operations::get_budget_tool()),
        )
        .route(
            routes!(budget_operations::set_budget),
            OperationPolicy::new(owners.clone(), budget_operations::set_budget_tool()),
        )
        .route(
            routes!(people_operations::get_people_search),
            OperationPolicy::new(reads.clone(), people_operations::get_people_search_tool()),
        )
        .route(
            routes!(people_operations::set_people_search),
            OperationPolicy::new(owners.clone(), people_operations::set_people_search_tool()),
        )
        .route(
            routes!(connection_operations::list_connections),
            OperationPolicy::new(
                reads.clone(),
                connection_operations::list_connections_tool(),
            ),
        )
        .route(
            routes!(connection_operations::get_connection),
            OperationPolicy::new(reads.clone(), connection_operations::get_connection_tool()),
        )
        .route(
            routes!(connection_operations::set_connection),
            OperationPolicy::new(owners.clone(), connection_operations::set_connection_tool()),
        )
        .route(
            routes!(connection_operations::remove_connection),
            OperationPolicy::new(
                owners.clone(),
                connection_operations::remove_connection_tool(),
            ),
        )
}

fn find_tools_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("find_tools"))
        .description("Find tools for marketing, sales, people and search work by words, area, price or whether they work without a key. Each tool names the job it does, what it costs and whether the workspace needs a key of its own; the best fits come first.")
        .hints(ToolHints::reads())
}

fn describe_tool_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("describe_tool"))
        .description("Read one tool: what it takes, what one result holds, an example, its prices and the terms of its service.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "toolId")
}

fn price_tool_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("price_tool"))
        .no_outside_text()
        .description("Get the most a run of a tool with this input can cost, and whether it is long work, before it runs. Nothing is called.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "toolId")
}

fn find_jobs_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("find_jobs"))
        .description("Find jobs, such as the work email of a person or the technologies of a site, by words or area. A job is done by several tools that take and give the same; each job says how many work without a key.")
        .hints(ToolHints::reads())
}

fn describe_job_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("describe_job"))
        .description("Read one job with what it takes, what one result holds and the tools that do it, those without a key and the cheaper first.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "jobId")
}

fn asked_of(search: ToolboxSearch, rates: Rates) -> Asked {
    Asked {
        words: search.q.unwrap_or_default(),
        area: search.area.filter(|area| !area.is_empty()),
        most_usd: search.most_usd,
        keyless: search.keyless.unwrap_or_default(),
        rates,
    }
}

fn page_of<T>(found: impl Iterator<Item = T>, page: Paging) -> Vec<T> {
    let offset = usize::try_from(page.offset()).unwrap_or(usize::MAX);
    let limit = usize::try_from(page.limit()).unwrap_or(usize::MAX);
    found.skip(offset).take(limit).collect()
}

pub(crate) fn tool_in<'a>(library: &'a Library, id: &str) -> ApiResult<&'a Tool> {
    let tool = library.catalog.tools.get(id);
    Ok(tool.ok_or_else(|| Problem::not_found(NO_TOOL))?)
}

/// Find tools
#[utoipa::path(
    get,
    path = "/v1/toolbox/tools",
    operation_id = "findTools",
    params(ToolboxSearch, Paging),
    responses((status = 200, description = "The tools that fit, the best first.", body = Vec<ToolboxTool>))
)]
async fn find_tools(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Query(search): Query<ToolboxSearch>,
    Query(page): Query<Paging>,
) -> ApiResult<Json<Vec<ToolboxTool>>> {
    let library = Library::for_scope(&cx, &caller.scope()).await?;
    let catalog = &library.catalog;
    let asked = asked_of(search, rates::today(&cx).await);
    let found = library.index.tools(&asked).into_iter();
    let found = found.filter_map(|id| catalog.tools.get(id));
    let found = page_of(found, page);
    Ok(Json(
        found
            .into_iter()
            .map(|tool| ToolboxTool::of(catalog, tool, &asked.rates))
            .collect(),
    ))
}

/// Read one tool
#[utoipa::path(
    get,
    path = "/v1/toolbox/tools/{id}",
    operation_id = "describeTool",
    params(("id" = String, Path, description = "The tool, such as `example.email-find`.")),
    responses((status = 200, description = "The tool.", body = ToolboxToolDetails))
)]
async fn describe_tool(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<String>,
) -> ApiResult<Json<ToolboxToolDetails>> {
    let library = Library::for_scope(&cx, &caller.scope()).await?;
    let tool = tool_in(&library, &id)?;
    let rates = rates::today(&cx).await;
    Ok(Json(ToolboxToolDetails::of(&library.catalog, tool, &rates)))
}

/// Price a run of a tool
#[utoipa::path(
    post,
    path = "/v1/toolbox/tools/{id}/price",
    operation_id = "priceTool",
    params(("id" = String, Path, description = "The tool.")),
    request_body = ToolboxInput,
    responses((status = 200, description = "The most the run can cost.", body = ToolboxPriced))
)]
async fn price_tool(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<String>,
    Body(asked): Body<ToolboxInput>,
) -> ApiResult<Json<ToolboxPriced>> {
    let library = Library::for_scope(&cx, &caller.scope()).await?;
    let tool = tool_in(&library, &id)?;
    let rates = rates::today(&cx).await;
    let connected = connections::of_scope(&cx, &caller.scope()).await?;
    let request = request_of((&library.catalog, &connected), tool, asked.input, &rates)?;
    let runner = runner_of(&cx, &caller.scope(), tool).await?;
    let priced = runner.price(&cx.call(&caller.0.workspace), request).await?;
    Ok(Json(ToolboxPriced::new(
        &priced.most,
        priced.waits,
        priced.longest_seconds,
    )))
}

/// Find jobs
#[utoipa::path(
    get,
    path = "/v1/toolbox/jobs",
    operation_id = "findJobs",
    params(ToolboxSearch, Paging),
    responses((status = 200, description = "The jobs that fit, the best first.", body = Vec<ToolboxJob>))
)]
async fn find_jobs(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Query(search): Query<ToolboxSearch>,
    Query(page): Query<Paging>,
) -> ApiResult<Json<Vec<ToolboxJob>>> {
    let library = Library::for_scope(&cx, &caller.scope()).await?;
    let catalog = &library.catalog;
    let asked = asked_of(search, rates::today(&cx).await);
    let found = library.index.jobs(&asked).into_iter();
    let found = found.filter_map(|id| catalog.jobs.get(id));
    let found = page_of(found, page);
    Ok(Json(
        found
            .into_iter()
            .map(|job| ToolboxJob::of(catalog, job))
            .collect(),
    ))
}

/// Read one job
#[utoipa::path(
    get,
    path = "/v1/toolbox/jobs/{id}",
    operation_id = "describeJob",
    params(("id" = String, Path, description = "The job, such as `person.email.find`.")),
    responses((status = 200, description = "The job and its tools.", body = ToolboxJobDetails))
)]
async fn describe_job(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<String>,
) -> ApiResult<Json<ToolboxJobDetails>> {
    let library = Library::for_scope(&cx, &caller.scope()).await?;
    let catalog = &library.catalog;
    let job = catalog.jobs.get(&id).ok_or_else(job_not_found)?;
    let asked = Asked {
        rates: rates::today(&cx).await,
        ..Asked::default()
    };
    let ranked = library.index.tools(&asked).into_iter();
    let doing = ranked.filter_map(|tool| catalog.tools.get(tool));
    let doing = doing.filter(|tool| tool.does.as_deref() == Some(job.id.as_str()));
    let tools = doing.map(|tool| ToolboxTool::of(catalog, tool, &asked.rates));
    let tools = tools.collect();
    Ok(Json(ToolboxJobDetails::of(catalog, job, tools)))
}

/// The request a runner gets for this input, after its check, with the workspace's connection to the tool's own
/// service: its open fields and its keys, opened.
pub(crate) fn request_of(
    (catalog, connected): (&Catalog, &Connected),
    tool: &Tool,
    input: Map<String, Value>,
    rates: &Rates,
) -> ApiResult<RunRequest> {
    let problems = tool.input.problems(&input);
    if !problems.is_empty() {
        return Err(Problem::invalid(CHECK_INPUT, problems).into());
    }
    let input = tool.input.with_defaults(input);
    let request = unchecked_request((catalog, connected), tool, input, rates);
    Ok(request.ok_or_else(|| Problem::not_found(NO_TOOL))?)
}

/// The same with an input that nobody checked, for the price of a call whose input is not all known yet. Nothing for a
/// tool whose service the catalog lacks.
pub(crate) fn unchecked_request(
    (catalog, connected): (&Catalog, &Connected),
    tool: &Tool,
    input: Map<String, Value>,
    rates: &Rates,
) -> Option<RunRequest> {
    let provider = catalog.provider_of(tool)?;
    Some(RunRequest {
        provider: provider.clone(),
        tool: tool.clone(),
        job: catalog.job_of(tool).map(Cow::into_owned),
        input,
        open: connected.open_of(&provider.id),
        keys: connected.keys_of(&provider.id),
        place: Place::First,
        keep_raw: false,
        rates: rates.clone(),
    })
}

/// The plugin that runs a tool: the one for described calls, a workspace's own tool server, or the plugin made for the
/// service, named `ever.tools.<service>`.
pub(crate) async fn runner_for(
    cx: &ModuleContext,
    scope: &TenantScope,
    tool: &Tool,
) -> Result<Arc<dyn ToolRunner>, Unavailable> {
    let part = match tool.runs {
        Runs::Http => "ever.tools.http".to_owned(),
        Runs::Mcp => "ever.tools.mcp".to_owned(),
        Runs::Native => format!("ever.tools.{}", tool.provider()),
    };
    let part = PartId::parse(part).map_err(Unavailable::failed)?;
    cx.connected::<dyn ToolRunner>(scope, &part).await
}

/// The plugin that runs a tool, for an operation.
pub(crate) async fn runner_of(
    cx: &ModuleContext,
    scope: &TenantScope,
    tool: &Tool,
) -> ApiResult<Arc<dyn ToolRunner>> {
    Ok(runner_for(cx, scope, tool).await?)
}
