// SPDX-License-Identifier: Apache-2.0
//! The operations: their addresses, who may call them, and the tools agents get of them.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::CACHE_CONTROL;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::{Caller, Principal};
use ever_pinler_http::{
    ApiResult, Body, ModuleRouter, OperationPolicy, Paging, Path, Query, routes, with_headers,
};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use ever_pinler_plugin_api::undo::Undo;
use ever_pinler_projects_api::{ProjectPage, Projects as _};
use ever_pinler_workspaces_api::KeyScope;
use uuid::Uuid;

use crate::ownership::Ownership;
use crate::proof::OwnershipView;
use crate::reference::workspace_reference;
use crate::service::ProjectsService;
use crate::views::{
    ChosenTimeZoneView, ProjectInput, ProjectNameInput, ProjectView, RenamedProject, TimeZoneInput,
    TimeZoneView,
};

/// Why the list tool takes two inputs the old one did not.
const PAGES: &str =
    "An agent can page through a long list now; without them it gets the first page as before.";
/// Why an input of the tool names its default.
const FILLED_IN: &str = "The default the description names stands in the schema too.";

/// What the demo says instead of looking at somebody's site.
const NOT_IN_DEMO: &str =
    "The demo does not read outside sites. Open your own workspace to read this page.";

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    let people = AccessRule::signed_in().browser_too();
    let readers = people.clone().integration(KeyScope::Read.name());
    let outside = people.clone().not_in_demo(NOT_IN_DEMO);
    let never_kept = [(CACHE_CONTROL, "private, no-store")];
    ModuleRouter::new()
        .route(
            routes!(list_projects),
            OperationPolicy::new(readers.clone(), list_tool()),
        )
        .route(
            routes!(create_project),
            OperationPolicy::new(people.clone(), create_tool()),
        )
        .route(
            with_headers(routes!(get_project), never_kept),
            OperationPolicy::new(readers.clone(), get_tool()),
        )
        .route(
            routes!(rename_project),
            OperationPolicy::new(people.clone(), rename_tool()),
        )
        .route(
            routes!(get_project_time_zone),
            OperationPolicy::new(readers, time_zone_tool()),
        )
        .route(
            routes!(set_project_time_zone),
            OperationPolicy::new(people.clone(), choose_time_zone_tool()),
        )
        .route(
            routes!(get_project_ownership),
            OperationPolicy::new(people, ownership_tool()),
        )
        .route(
            routes!(check_project_ownership),
            OperationPolicy::new(outside, check_tool()),
        )
}

fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_projects"))
        .no_outside_text()
        .description("List accessible research projects.")
        .hints(ToolHints::reads())
        .differs("limit", PAGES)
        .differs("offset", PAGES)
}

fn create_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("create_project"))
        .no_outside_text()
        .description(
            "Create a research project for a domain. Market defaults to US and language to en.",
        )
        .hints(hints.open_world(false))
        .trim(&["name", "domain"])
        .differs(
            "domain",
            "The server reads the site as a host name, which already bounds its length.",
        )
        .differs("market", FILLED_IN)
        .differs("language", FILLED_IN)
}

fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_project"))
        .no_outside_text()
        .description("Read one project with its domain, market and language.")
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

fn rename_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("rename_project"))
        .description("Give a project another name. Its site, market and language stay.")
        .undone_by(Undo::by(ToolName::from_static("rename_project")).answer("name", "before"))
        .hints(hints.open_world(false))
        .trim(&["name"])
        .rename(Member::path("id"), "projectId")
}

fn time_zone_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_project_time_zone"))
        .description(
            "Read the time zone a project goes by: when its day begins and when planned work starts. UTC when nobody chose one.",
        )
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

fn choose_time_zone_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("set_project_time_zone"))
        .description(
            "Choose the time zone a project goes by, as a name of the IANA list such as Europe/Berlin. Null goes back to UTC.",
        )
        .undone_by(
            Undo::by(ToolName::from_static("set_project_time_zone")).answer("timeZone", "before"),
        )
        .hints(hints.open_world(false))
        .rename(Member::path("id"), "projectId")
}

fn ownership_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_site_ownership"))
        .description(
            "Read whether the owner of the project's site proved it set the site up in this project, and how to prove it: a TXT record on the domain or a meta tag on the home page, both holding the project's token. Give the person the record or the tag to add.",
        )
        .hints(ToolHints::reads())
        .rename(Member::path("id"), "projectId")
}

fn check_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("check_site_ownership"))
        .description(
            "Look for the TXT record and the meta tag again, once the person says they added one. The answer says whether ownership is proven, by which, or what is missing. A record or tag taken away ends the proof at the next check.",
        )
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
}

/// List accessible projects
#[utoipa::path(
    get,
    path = "/v1/projects",
    operation_id = "listProjects",
    params(Paging),
    responses((status = 200, description = "The projects, the newest first.", body = Vec<ProjectView>))
)]
async fn list_projects(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Query(page): Query<Paging>,
) -> ApiResult<Json<Vec<ProjectView>>> {
    let page = ProjectPage {
        limit: page.limit(),
        offset: page.offset(),
    };
    let call = cx.call(&caller.workspace);
    let found = ProjectsService(cx).list(&call, page).await?;
    Ok(Json(found.into_iter().map(ProjectView::from).collect()))
}

/// Create a research project
///
/// A visitor makes at most three. The sentence of the refusal says so.
#[utoipa::path(
    post,
    path = "/v1/projects",
    operation_id = "createProject",
    request_body = ProjectInput,
    responses((status = 201, description = "The project.", body = ProjectView))
)]
async fn create_project(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Body(input): Body<ProjectInput>,
) -> ApiResult<(StatusCode, Json<ProjectView>)> {
    let call = cx.call(&caller.workspace);
    let made = ProjectsService(cx).create(&call, input.into()).await??;
    Ok((StatusCode::CREATED, Json(made.into())))
}

/// Read one project
#[utoipa::path(
    get,
    path = "/v1/projects/{id}",
    operation_id = "getProject",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The project.", body = ProjectView))
)]
async fn get_project(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ProjectView>> {
    let call = cx.call(&caller.workspace);
    let found = ProjectsService(cx).find(&call, id.into()).await??;
    let project = ProjectView::from(found);
    if !works_in_a_browser(&caller) {
        return Ok(Json(project));
    }
    let reference = workspace_reference(&caller.workspace.name);
    Ok(Json(project.in_workspace(reference)))
}

/// Rename a project
///
/// Its site, its market and its language stay, because what was measured belongs to them.
#[utoipa::path(
    patch,
    path = "/v1/projects/{id}",
    operation_id = "renameProject",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = ProjectNameInput,
    responses((status = 200, description = "The name as it is now, and the one before.", body = RenamedProject))
)]
async fn rename_project(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<ProjectNameInput>,
) -> ApiResult<Json<RenamedProject>> {
    let service = ProjectsService(cx);
    let renamed = service
        .rename(&caller.scope(), id.into(), &input.name)
        .await?;
    let (name, before) = renamed;
    Ok(Json(RenamedProject { name, before }))
}

/// Read the time zone of a project
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/time-zone",
    operation_id = "getProjectTimeZone",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "The time zone, and whether somebody chose it.", body = TimeZoneView))
)]
async fn get_project_time_zone(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<TimeZoneView>> {
    let call = cx.call(&caller.workspace);
    let zone = ProjectsService(cx).time_zone(&call, id.into()).await??;
    Ok(Json(zone.into()))
}

/// Choose the time zone of a project
///
/// It says when a day of the project begins and when planned work starts. An older name of a place is kept under the name
/// it has today.
#[utoipa::path(
    put,
    path = "/v1/projects/{id}/time-zone",
    operation_id = "setProjectTimeZone",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = TimeZoneInput,
    responses((status = 200, description = "The time zone as it is now, and the one before.", body = ChosenTimeZoneView))
)]
async fn set_project_time_zone(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<TimeZoneInput>,
) -> ApiResult<Json<ChosenTimeZoneView>> {
    let scope = caller.scope();
    let service = ProjectsService(cx);
    let chosen = service.choose_time_zone(&scope, id.into(), input.time_zone);
    let (now, before) = chosen.await?;
    Ok(Json(ChosenTimeZoneView::of(now, before)))
}

/// Whether a person sits in front of it, and not a program with a key.
const fn works_in_a_browser(caller: &Principal) -> bool {
    matches!(
        caller.caller,
        Caller::Account(_) | Caller::Visitor { .. } | Caller::LocalOwner
    )
}

/// Read whether the site's owner proved they set it up in this project
///
/// The owner proves it with a TXT record on the project's domain or a meta tag on its home page, both holding the project's
/// token. The token is made on the first read and never changes.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/ownership",
    operation_id = "getProjectOwnership",
    params(("id" = Uuid, Path, description = "The project.")),
    responses((status = 200, description = "What proves it, and whether it is there.", body = OwnershipView))
)]
async fn get_project_ownership(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<OwnershipView>> {
    let ownership = Ownership::of(&cx, &caller.workspace);
    Ok(Json(ownership.read(id.into()).await?))
}

/// Look for the ownership record and tag again
///
/// Reads the TXT records of the domain, then its home page. The result replaces the last one, so a record and tag both taken
/// away end the proof. A check that could not look at what proved the site leaves the proof as it was: `lastSeenAt` is then
/// older than `checkedAt`. A site is checked once a minute at the most.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/ownership/check",
    operation_id = "checkProjectOwnership",
    params(("id" = Uuid, Path, description = "The project.")),
    responses(
        (
            status = 200,
            description = "The check ran. `verified` says whether ownership is proven, `problems` what is missing.",
            body = OwnershipView
        ),
        (status = 429, description = "The last check of this site began less than a minute ago.")
    )
)]
async fn check_project_ownership(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<OwnershipView>> {
    let ownership = Ownership::of(&cx, &caller.workspace);
    Ok(Json(ownership.check(id.into()).await?))
}
