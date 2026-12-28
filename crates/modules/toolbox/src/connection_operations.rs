// SPDX-License-Identifier: Apache-2.0
//! The operations on connections: what a workspace filled in for a service, and an owner saving or removing it.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_catalog_api::{FieldFormat, Provider};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_events::{AuditEntry, Door};
use ever_pinler_http::{ApiError, ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use ever_pinler_tool_runner_api::Keys;
use ever_pinler_toolbox_api::people_search_off;
use ever_pinler_vault::{Vault, VaultError};
use serde_json::Value;

use crate::CONNECTION_CHANGED;
use crate::connections::table::Model;
use crate::connections::{self, Connected};
use crate::library::Library;
use crate::operations::{request_of, runner_of, tool_in};
use crate::run_operations::{not_connected, started};
use crate::runs::{LONGEST_WAIT_SECONDS, starter_of};
use crate::views::{
    ToolboxConnection, ToolboxConnectionChange, ToolboxConnectionCheck, ToolboxConnectionField,
};
use crate::{people, rates};

const NO_SERVICE: &str = "Service was not found.";

pub(crate) fn list_connections_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_tool_connections"))
        .description("List the services the workspace connected, with the fields it filled in, such as the address of a server it runs itself, and whether their tools can run now. Keys are never shown.")
        .hints(ToolHints::reads())
}

pub(crate) fn get_connection_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_tool_connection"))
        .description("Read what connecting a service takes and what the workspace filled in for it. Keys are never shown.")
        .hints(ToolHints::reads())
        .rename(Member::path("service"), "serviceId")
}

pub(crate) fn set_connection_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("set_tool_connection"))
        .description("Connect a service for the workspace, or change its connection, with the fields it takes, such as the address of the server the workspace runs (a public https origin) or a key. Every field is checked before anything is kept or called. A key is kept sealed and never shown again; one left out stays as it was. Only an owner may.")
        .hints(hints)
        .rename(Member::path("service"), "serviceId")
}

pub(crate) fn check_connection_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(false);
    ToolNote::new(ToolName::from_static("check_tool_connection"))
        .description("Check that the workspace's connection to a service works: Pinler asks the service once, with the call its catalog entry names for that and the saved fields and key, and says whether it answered. The call is a run, kept in the history and counted in the budgets at the price the catalog gives it. When the catalog names no such call, nothing is asked and the answer says so.")
        .hints(hints.open_world(true))
        .rename(Member::path("service"), "serviceId")
}

pub(crate) fn remove_connection_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(true).idempotent(true);
    ToolNote::new(ToolName::from_static("remove_tool_connection"))
        .description("Remove the workspace's connection to a service. Its tools that need the connection stop running for the workspace. Only an owner may.")
        .hints(hints)
        .rename(Member::path("service"), "serviceId")
}

/// List the connections to services
#[utoipa::path(
    get,
    path = "/v1/toolbox/connections",
    operation_id = "listToolConnections",
    responses((status = 200, description = "The connections, by the id of the service.", body = Vec<ToolboxConnection>))
)]
pub(crate) async fn list_connections(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
) -> ApiResult<Json<Vec<ToolboxConnection>>> {
    let scope = caller.scope();
    let library = Library::for_scope(&cx, &scope).await?;
    let txn = cx.txn(&scope).await?;
    let saved = connections::all(&txn).await?;
    txn.rollback().await?;
    let views = saved.iter().filter_map(|connection| {
        let provider = library.catalog.providers.get(&connection.service)?;
        Some(view_of(cx.vault(), provider, Some(connection)))
    });
    Ok(Json(views.collect()))
}

/// Read the connection to a service
#[utoipa::path(
    get,
    path = "/v1/toolbox/connections/{service}",
    operation_id = "getToolConnection",
    params(("service" = String, Path, description = "The id of the service, such as `example`.")),
    responses((status = 200, description = "What it takes and what was filled in.", body = ToolboxConnection))
)]
pub(crate) async fn get_connection(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(service): Path<String>,
) -> ApiResult<Json<ToolboxConnection>> {
    let scope = caller.scope();
    let provider = provider_in(&cx, &scope, &service).await?;
    let txn = cx.txn(&scope).await?;
    let saved = connections::find(&txn, &service).await?;
    txn.rollback().await?;
    Ok(Json(view_of(cx.vault(), &provider, saved.as_ref())))
}

/// Connect a service
///
/// Saves the fields of the connection in place of those before. Every field is checked first: the address of a server
/// the person runs must be a public origin over https. Nothing is kept and nothing is called when one is refused. Keys
/// are sealed for the workspace and never shown again; a key left out stays as it was kept.
#[utoipa::path(
    put,
    path = "/v1/toolbox/connections/{service}",
    operation_id = "setToolConnection",
    params(("service" = String, Path, description = "The id of the service.")),
    request_body = ToolboxConnectionChange,
    responses((status = 200, description = "The connection as it is now.", body = ToolboxConnection))
)]
pub(crate) async fn set_connection(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(service): Path<String>,
    Body(change): Body<ToolboxConnectionChange>,
) -> ApiResult<Json<ToolboxConnection>> {
    let scope = caller.scope();
    let provider = provider_in(&cx, &scope, &service).await?;
    if provider.access.fields.is_empty() {
        let sentence = format!("{} takes no connection.", provider.title);
        return Err(Problem::conflict("no_connection", sentence).into());
    }
    let workspace = scope.workspace();
    let txn = cx.txn(&scope).await?;
    let before = connections::find(&txn, &service).await?;
    let kept = before.as_ref().map(|row| keys_of(cx.vault(), row));
    let checked =
        connections::checked_fields(&provider, &change.fields, &kept.unwrap_or_default())?;
    let sealed = connections::sealed_keys(cx.vault(), workspace, &provider.id, &checked.keys);
    let sealed = sealed.map_err(no_sealing_key)?;
    let open_names = checked.open.keys().cloned();
    let key_names = checked.keys.iter().map(|(field, _)| field.to_owned());
    let names: Vec<String> = open_names.chain(key_names).collect();
    let connection = Model {
        id: cx.ids().next(),
        workspace_id: workspace.uuid(),
        service: provider.id.clone(),
        open: Value::Object(checked.open),
        sealed_keys: sealed,
        changed_by: starter_of(&caller.0),
        changed_at: cx.now(),
    };
    connections::save(&txn, connection).await?;
    let entry = AuditEntry::by_caller(CONNECTION_CHANGED, &caller.0, Door::Api)
        .detail("service", provider.id.as_str())
        .detail("change", "saved")
        .detail("fields", names);
    cx.audit().write(&txn, entry).await?;
    let saved = connections::find(&txn, &service).await?;
    txn.commit().await?;
    Ok(Json(view_of(cx.vault(), &provider, saved.as_ref())))
}

/// Remove the connection to a service
#[utoipa::path(
    delete,
    path = "/v1/toolbox/connections/{service}",
    operation_id = "removeToolConnection",
    params(("service" = String, Path, description = "The id of the service.")),
    responses((status = 200, description = "What connecting it takes, without a connection.", body = ToolboxConnection))
)]
pub(crate) async fn remove_connection(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(service): Path<String>,
) -> ApiResult<Json<ToolboxConnection>> {
    let scope = caller.scope();
    let provider = provider_in(&cx, &scope, &service).await?;
    let txn = cx.txn(&scope).await?;
    if connections::remove(&txn, &service).await? {
        let entry = AuditEntry::by_caller(CONNECTION_CHANGED, &caller.0, Door::Api)
            .detail("service", provider.id.as_str())
            .detail("change", "removed");
        cx.audit().write(&txn, entry).await?;
    }
    txn.commit().await?;
    Ok(Json(view_of(cx.vault(), &provider, None)))
}

/// Check the connection to a service
///
/// Asks the service once, with the call the catalog names to prove a connection, through the same runner and the same
/// rules as a run: its origin only, the workspace's own key, the budgets at the price the catalog gives that call. The
/// call is a run of its tool and is kept in the history. A service the catalog names no such call for is not asked.
#[utoipa::path(
    post,
    path = "/v1/toolbox/connections/{service}/check",
    operation_id = "checkToolConnection",
    params(("service" = String, Path, description = "The id of the service.")),
    responses((status = 200, description = "Whether the service answered with the connection.", body = ToolboxConnectionCheck))
)]
pub(crate) async fn check_connection(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(service): Path<String>,
) -> ApiResult<Json<ToolboxConnectionCheck>> {
    let scope = caller.scope();
    let library = Library::for_scope(&cx, &scope).await?;
    let catalog = &library.catalog;
    let provider = catalog.providers.get(&service);
    let provider = provider.ok_or_else(|| Problem::not_found(NO_SERVICE))?;
    let Some(probe) = &provider.probe else {
        let sentence = format!(
            "The catalog names no call to check {} with, so it was not asked. Run one of its tools to try the connection.",
            provider.title
        );
        return Ok(Json(unchecked(provider, None, sentence)));
    };
    let tool = tool_in(&library, &probe.tool)?;
    let connected = connections::of_scope(&cx, &scope).await?;
    if !connected.can_run(provider) {
        return Err(not_connected(provider).into());
    }
    if people::is_personal(catalog, tool) && !people::is_on(&cx, &scope).await? {
        return Err(people_search_off().into());
    }
    let rates = rates::today(&cx).await;
    let request = request_of((catalog, &connected), tool, probe.input.clone(), &rates)?;
    let runner = runner_of(&cx, &scope, tool).await?;
    let priced = runner
        .price(&cx.call(&caller.0.workspace), request.clone())
        .await?;
    if priced.waits || priced.longest_seconds > LONGEST_WAIT_SECONDS {
        let sentence = format!(
            "The call that checks {} is long work, so it was not made here. Run {} to try the connection.",
            provider.title, tool.id
        );
        return Ok(Json(unchecked(provider, Some(&tool.id), sentence)));
    }
    let run = Box::pin(started(&cx, &caller, &request, &priced)).await?;
    let ok = run.state != "failed";
    let message = match run.error.clone() {
        Some(error) if !ok => error,
        _ => format!("{} answered with this connection.", provider.title),
    };
    Ok(Json(ToolboxConnectionCheck {
        service: provider.id.clone(),
        checked: true,
        ok,
        message,
        tool: Some(tool.id.clone()),
        run: Some(run.into()),
    }))
}

/// The answer of a check that asked nothing.
fn unchecked(provider: &Provider, tool: Option<&str>, message: String) -> ToolboxConnectionCheck {
    ToolboxConnectionCheck {
        service: provider.id.clone(),
        checked: false,
        ok: false,
        message,
        tool: tool.map(str::to_owned),
        run: None,
    }
}

async fn provider_in(
    cx: &ModuleContext,
    scope: &TenantScope,
    service: &str,
) -> ApiResult<Provider> {
    let library = Library::for_scope(cx, scope).await?;
    let provider = library.catalog.providers.get(service).cloned();
    Ok(provider.ok_or_else(|| Problem::not_found(NO_SERVICE))?)
}

/// The keys of a connection, opened. Keys that no longer open, because the operator changed the sealing key, count as
/// none, so a person enters them again.
fn keys_of(vault: &dyn Vault, row: &Model) -> Keys {
    let workspace = WorkspaceId(row.workspace_id);
    connections::keys_of_row(vault, workspace, row).unwrap_or_default()
}

/// The answer when keys cannot be sealed, in the words the host gives for an account.
fn no_sealing_key(error: VaultError) -> ApiError {
    let sentence = "Keys cannot be saved, because this installation has no key to seal them with. Whoever runs it \
                    can set PINLER_CREDENTIALS_SECRET.";
    ApiError::from(Problem::unavailable("no_sealing_key", sentence)).log(error)
}

/// What connecting a service takes and what the workspace filled in. A key shows only whether it is kept.
fn view_of(vault: &dyn Vault, provider: &Provider, saved: Option<&Model>) -> ToolboxConnection {
    let connected = Connected::of(saved.cloned(), |row| keys_of(vault, row));
    let open = connected.open_of(&provider.id);
    let keys = connected.keys_of(&provider.id);
    let fields = provider
        .access
        .fields
        .iter()
        .map(|field| ToolboxConnectionField {
            id: field.id.clone(),
            label: field.label.clone(),
            secret: field.secret,
            optional: field.optional,
            format: field.format.map(|format| match format {
                FieldFormat::Origin => "origin".to_owned(),
                FieldFormat::Email => "email".to_owned(),
            }),
            help: field.help.clone(),
            options: field.options.clone(),
            value: open
                .get(&field.id)
                .and_then(Value::as_str)
                .filter(|_| !field.secret)
                .map(str::to_owned),
            kept: field.secret && keys.get(&field.id).is_some(),
        });
    ToolboxConnection {
        service: provider.id.clone(),
        title: provider.title.clone(),
        connected: saved.is_some(),
        can_run: connected.can_run(provider),
        fields: fields.collect(),
        changed_by: saved.map(|saved| saved.changed_by.clone()),
        changed_at: saved.map(|saved| saved.changed_at),
    }
}
