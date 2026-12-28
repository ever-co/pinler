// SPDX-License-Identifier: Apache-2.0
//! The operations on runs: running a tool or a job, and reading what was run.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse as _, Response};
use ever_pinler_auth::SignedIn;
use ever_pinler_catalog_api::Provider;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiResult, Body, Paging, Path, Query};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote, ToolPolicy};
use ever_pinler_tool_runner_api::{Priced, RunRequest};
use ever_pinler_toolbox_api::people_search_off;
use sea_orm::prelude::Uuid;
use serde_json::Value;

use crate::budgets;
use crate::connections::{self, needs_connection, needs_no_key};
use crate::file::csv;
use crate::job_start::{self, Starter, takes_a_while};
use crate::library::Library;
use crate::operations::{request_of, runner_of, tool_in};
use crate::people;
use crate::rates;
use crate::runs::calls::while_waited_for;
use crate::runs::job::{to_end_if_lost, to_erase, to_run};
use crate::runs::table::Model;
use crate::runs::{NEEDS_CONNECTION, NEEDS_KEY, begun, is_working, starter_of, store};
use crate::views::{ToolboxFileForm, ToolboxInput, ToolboxJobInput, ToolboxRun};

const NO_RUN: &str = "Run was not found.";
const TOO_LARGE: &str =
    "The result has too many columns or is too large for a CSV file. Download it as JSON.";
/// What the demo says instead of calling a service.
pub(crate) const NOT_IN_DEMO: &str =
    "The demo does not call outside services. Open your own workspace to run a tool.";

pub(crate) fn run_tool_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("run_tool"))
        .description("Run a tool with this input. A short run answers with its result; long work answers with the run, which an agent reads again with get_tool_run until its state is no longer working. State nothing means the tool found nothing, which is no failure. Ask price_tool first when the tool costs money.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "toolId")
        .priced_by(ToolName::from_static("price_tool"))
}

pub(crate) fn run_job_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("run_job"))
        .description("Run a job without naming a tool: Pinler asks the tools of the job that can run, the cheapest for this input first, and after a miss or a failure of a service it asks the next one, within mostUsd. When the answer of a service was lost, the service may have counted the call: the run ends, its price counts, and only the person decides whether to run it again. The run names the tool that answered, the tools it left with why and what each cost, and the input fields the tool did not apply. Long work answers with the run; read it again with get_tool_run.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "jobId")
}

/// The file of a run is for people; an agent reads the run itself.
pub(crate) fn run_file_policy() -> ToolPolicy {
    ToolPolicy::exempt("A file to download; agents read the run with get_tool_run.")
}

pub(crate) fn list_runs_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_tool_runs"))
        .description("List the runs of tools in the workspace, the newest first, with their state, result, cost and whose key they used.")
        .hints(ToolHints::reads())
}

pub(crate) fn get_run_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_tool_run"))
        .description(
            "Read one run of a tool: its state, its result or why it failed, and what it cost.",
        )
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "runId")
}

/// Run a tool
///
/// Long work, and a tool whose call may take longer than the usual thirty seconds, goes on in the background and answers
/// 202 with the run.
#[utoipa::path(
    post,
    path = "/v1/toolbox/tools/{id}/runs",
    operation_id = "runTool",
    params(("id" = String, Path, description = "The tool.")),
    request_body = ToolboxInput,
    responses(
        (status = 200, description = "The run, ended.", body = ToolboxRun),
        (status = 202, description = "The run, going on in the background.", body = ToolboxRun),
    )
)]
pub(crate) async fn run_tool(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<String>,
    Body(asked): Body<ToolboxInput>,
) -> ApiResult<(StatusCode, Json<ToolboxRun>)> {
    let library = Library::for_scope(&cx, &caller.scope()).await?;
    let tool = tool_in(&library, &id)?;
    let rates = rates::today(&cx).await;
    let scope = caller.scope();
    let connected = connections::of_scope(&cx, &scope).await?;
    let request = request_of((&library.catalog, &connected), tool, asked.input, &rates)?;
    if !connected.can_run(&request.provider) {
        return Err(not_connected(&request.provider).into());
    }
    if people::is_personal(&library.catalog, tool) && !people::is_on(&cx, &scope).await? {
        return Err(people_search_off().into());
    }
    let runner = runner_of(&cx, &scope, tool).await?;
    let priced = runner
        .price(&cx.call(&caller.0.workspace), request.clone())
        .await?;
    let run = Box::pin(started(&cx, &caller, &request, &priced)).await?;
    let status = if is_working(&run) {
        StatusCode::ACCEPTED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(run.into())))
}

/// Starts a run of one tool at the price its runner gave: the budgets are asked at the most it may cost, the run is kept,
/// and a short one makes its call while the caller waits. Long work, and a tool whose call may take longer than the usual
/// thirty seconds, is left to a job: the run comes back still working.
pub(crate) async fn started(
    cx: &ModuleContext,
    caller: &SignedIn,
    request: &RunRequest,
    priced: &Priced,
) -> ApiResult<Model> {
    let scope = caller.scope();
    let mut run = begun(cx.ids().next(), request, starter_of(&caller.0), cx.now());
    run.held_usd = priced.most.usd;
    let in_background = takes_a_while(priced);
    let txn = cx.txn(&scope).await?;
    let asked = budgets::Asked::new(&run.started_by, priced.most.usd);
    budgets::check(&txn, &asked, cx.now()).await??;
    let run = store::add(&txn, run).await?;
    cx.jobs().add(&txn, to_erase(&run)).await?;
    if in_background {
        cx.jobs().add(&txn, to_run(&run)).await?;
    } else {
        cx.jobs()
            .add(&txn, to_end_if_lost(&run, priced.longest_seconds))
            .await?;
    }
    txn.commit().await?;
    if in_background {
        return Ok(run);
    }
    Ok(while_waited_for(cx, &caller.0.workspace, run).await?)
}

/// Run a job
///
/// Asks the tools of the job one after another until one finds something. A run that goes on longer than the caller
/// waits answers 202 with the run.
#[utoipa::path(
    post,
    path = "/v1/toolbox/jobs/{id}/runs",
    operation_id = "runJob",
    params(("id" = String, Path, description = "The job.")),
    request_body = ToolboxJobInput,
    responses(
        (status = 200, description = "The run, ended.", body = ToolboxRun),
        (status = 202, description = "The run, going on in the background.", body = ToolboxRun),
    )
)]
pub(crate) async fn run_job(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<String>,
    Body(asked): Body<ToolboxJobInput>,
) -> ApiResult<(StatusCode, Json<ToolboxRun>)> {
    let scope = caller.scope();
    let by = Starter {
        name: starter_of(&caller.0),
        request: None,
    };
    let place = (&scope, &caller.0.workspace);
    let run = job_start::start(&cx, place, (id.as_str(), &asked), by).await?;
    let status = if is_working(&run) {
        StatusCode::ACCEPTED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(run.into())))
}

/// Why a tool of this service cannot run for the workspace yet: it needs a key, or a connection.
pub(crate) fn not_connected(provider: &Provider) -> Problem {
    if needs_connection(provider) && needs_no_key(provider) {
        let sentence = format!("Connect {} first.", provider.title);
        return Problem::conflict(NEEDS_CONNECTION, sentence);
    }
    let sentence = format!("Connect your own key for {} first.", provider.title);
    Problem::conflict(NEEDS_KEY, sentence)
}

/// List the runs of tools
#[utoipa::path(
    get,
    path = "/v1/toolbox/runs",
    operation_id = "listToolRuns",
    params(Paging),
    responses((status = 200, description = "The runs, the newest first.", body = Vec<ToolboxRun>))
)]
pub(crate) async fn list_tool_runs(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Query(page): Query<Paging>,
) -> ApiResult<Json<Vec<ToolboxRun>>> {
    let txn = cx.txn(&caller.scope()).await?;
    let runs = store::list(&txn, page.limit(), page.offset()).await?;
    txn.rollback().await?;
    Ok(Json(runs.into_iter().map(ToolboxRun::from).collect()))
}

/// Read one run of a tool
#[utoipa::path(
    get,
    path = "/v1/toolbox/runs/{id}",
    operation_id = "getToolRun",
    params(("id" = Uuid, Path, description = "The run.")),
    responses((status = 200, description = "The run.", body = ToolboxRun))
)]
pub(crate) async fn get_tool_run(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ToolboxRun>> {
    let txn = cx.txn(&caller.scope()).await?;
    let run = store::of_the_page(&txn, id).await?;
    txn.rollback().await?;
    let run = run.ok_or_else(|| Problem::not_found(NO_RUN))?;
    Ok(Json(run.into()))
}

/// Download the result of a run
///
/// The result as a file: `json` as it is kept, or `csv` with a line for each row.
#[utoipa::path(
    get,
    path = "/v1/toolbox/runs/{id}/file",
    operation_id = "getToolRunFile",
    params(("id" = Uuid, Path, description = "The run."), ToolboxFileForm),
    responses((status = 200, description = "The result as a file.", content_type = "text/csv", body = String))
)]
pub(crate) async fn get_tool_run_file(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<Uuid>,
    Query(form): Query<ToolboxFileForm>,
) -> ApiResult<Response> {
    let txn = cx.txn(&caller.scope()).await?;
    let run = store::of_the_page(&txn, id).await?;
    txn.rollback().await?;
    let run = run.ok_or_else(|| Problem::not_found(NO_RUN))?;
    let result = run.result.unwrap_or(Value::Null);
    let (body, kind, ending) = if form.form.as_deref() == Some("csv") {
        let written = csv(&result).ok_or_else(|| Problem::conflict("too_large", TOO_LARGE))?;
        (written, "text/csv; charset=utf-8", "csv")
    } else {
        let text = serde_json::to_string_pretty(&result).unwrap_or_default();
        (text, "application/json", "json")
    };
    let name = format!("attachment; filename=\"run-{id}.{ending}\"");
    let mut answer = body.into_response();
    let headers = answer.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    if let Ok(name) = HeaderValue::from_str(&name) {
        headers.insert(header::CONTENT_DISPOSITION, name);
    }
    Ok(answer)
}
