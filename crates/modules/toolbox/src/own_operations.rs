// SPDX-License-Identifier: Apache-2.0
//! The operations on the services a workspace describes itself.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use ever_pinler_auth::SignedIn;
use ever_pinler_catalog_api::Catalog;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};

use crate::library::Library;
use crate::own::openapi::{self, Asked};
use crate::own::table::Model;
use crate::own::{self, MOST_SERVICES};
use crate::runs::starter_of;
use crate::views::{ToolboxOpenApi, ToolboxOwnDraft, ToolboxOwnFiles, ToolboxOwnService};

const NO_SERVICE: &str = "Service was not found.";
const CHECK_FILES: &str = "Check the files of the service.";

pub(crate) fn list_own_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_own_tools"))
        .description("List the services the workspace describes itself, with their tools and files. Their tools are found, priced and run like those of the catalog.")
        .hints(ToolHints::reads())
}

pub(crate) fn set_own_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("set_own_tools"))
        .description("Describe a service of the workspace with its tools, in the files of the catalog: providers/<service>/provider.yaml, providers/<service>/tools/<tool>.yaml and examples/<service>/<tool>.json. The files take the place of those the service had. Each problem names its file and field.")
        .hints(hints)
        .rename(Member::path("service"), "service")
}

pub(crate) fn remove_own_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(true).idempotent(true);
    ToolNote::new(ToolName::from_static("remove_own_tools"))
        .no_outside_text()
        .description("Take away a service the workspace described, with its tools. Runs made with them stay in the history.")
        .hints(hints)
        .rename(Member::path("service"), "service")
}

pub(crate) fn draft_own_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("draft_own_tools"))
        .description("Draft the files of a service from the text of its OpenAPI 3 document, JSON or YAML: one tool for each operation. Nothing is kept; read the draft, change it and write it with set_own_tools. `left` names what was not taken.")
        .hints(ToolHints::reads())
        .rename(Member::path("service"), "service")
}

/// Draft the files of a service from its OpenAPI document
#[utoipa::path(
    post,
    path = "/v1/toolbox/own-tools/{service}/draft",
    operation_id = "draftOwnTools",
    params(("service" = String, Path, description = "The id of the service.")),
    request_body = ToolboxOpenApi,
    responses((status = 200, description = "The files, not kept.", body = ToolboxOwnDraft))
)]
pub(crate) async fn draft_own_tools(
    State(cx): State<ModuleContext>,
    _: SignedIn,
    Path(service): Path<String>,
    Body(given): Body<ToolboxOpenApi>,
) -> ApiResult<Json<ToolboxOwnDraft>> {
    let library = Library::of(&cx);
    let asked = Asked {
        service: &service,
        origin: given.origin.as_deref(),
        areas: &given.areas,
        today: cx.now().date(),
    };
    let draft = openapi::draft(&library.catalog, &asked, &given.openapi);
    let draft = draft.map_err(|sentence| Problem::invalid(sentence, Vec::new()))?;
    Ok(Json(ToolboxOwnDraft {
        files: draft.files,
        left: draft.left,
    }))
}

/// List the services of the workspace
#[utoipa::path(
    get,
    path = "/v1/toolbox/own-tools",
    operation_id = "listOwnTools",
    responses((status = 200, description = "The services, by their id.", body = Vec<ToolboxOwnService>))
)]
pub(crate) async fn list_own_tools(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
) -> ApiResult<Json<Vec<ToolboxOwnService>>> {
    let txn = cx.txn(&caller.scope()).await?;
    let services = own::all(&txn).await?;
    txn.rollback().await?;
    let catalog = &Library::of(&cx).catalog;
    let views = services.iter().map(|service| view(catalog, service));
    Ok(Json(views.collect()))
}

/// Describe a service of the workspace
#[utoipa::path(
    put,
    path = "/v1/toolbox/own-tools/{service}",
    operation_id = "setOwnTools",
    params(("service" = String, Path, description = "The id of the service.")),
    request_body = ToolboxOwnFiles,
    responses((status = 200, description = "The service with its tools.", body = ToolboxOwnService))
)]
pub(crate) async fn set_own_tools(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(service): Path<String>,
    Body(given): Body<ToolboxOwnFiles>,
) -> ApiResult<Json<ToolboxOwnService>> {
    let library = Library::of(&cx);
    if let Err(problems) = own::read(&library.catalog, &service, &given.files) {
        let problems = problems.into_iter().map(|problem| FieldProblem {
            path: problem.field.map_or_else(
                || problem.file.clone(),
                |field| format!("{}: {field}", problem.file),
            ),
            message: problem.message,
        });
        return Err(Problem::invalid(CHECK_FILES, problems.collect()).into());
    }
    let txn = cx.txn(&caller.scope()).await?;
    if own::others(&txn, &service).await? >= MOST_SERVICES {
        let sentence = format!("A workspace describes at most {MOST_SERVICES} services.");
        return Err(Problem::conflict("too_many_services", sentence).into());
    }
    let row = Model {
        id: cx.ids().next(),
        workspace_id: caller.0.workspace.id.uuid(),
        service,
        files: own::files_value(&given.files),
        changed_at: cx.now(),
        changed_by: starter_of(&caller.0),
    };
    own::set(&txn, row.clone()).await?;
    txn.commit().await?;
    Ok(Json(view(&library.catalog, &row)))
}

/// Take away a service of the workspace
#[utoipa::path(
    delete,
    path = "/v1/toolbox/own-tools/{service}",
    operation_id = "removeOwnTools",
    params(("service" = String, Path, description = "The id of the service.")),
    responses((status = 204, description = "It is gone."))
)]
pub(crate) async fn remove_own_tools(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(service): Path<String>,
) -> ApiResult<StatusCode> {
    let txn = cx.txn(&caller.scope()).await?;
    let was_there = own::remove(&txn, &service).await?;
    txn.commit().await?;
    if was_there {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(Problem::not_found(NO_SERVICE).into())
    }
}

fn view(catalog: &Catalog, service: &Model) -> ToolboxOwnService {
    let files: BTreeMap<String, String> = own::files_of(service);
    ToolboxOwnService {
        service: service.service.clone(),
        tools: own::tools_of(catalog, service),
        files,
        changed_at: service.changed_at,
    }
}
