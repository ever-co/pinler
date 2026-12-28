// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::{Grants, SignedIn, decide};
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::{ModuleContext, PartView};
use ever_pinler_plugin_api::manifest::PartKind;
use uuid::Uuid;

use crate::views::change::{SaveAccount, SaveMoreAccount, SaveSettings, SwitchPart};
use crate::views::plugin::PluginView;
use crate::{change, checks};

/// Lists the plugins that run here.
#[utoipa::path(
    get,
    path = "/v1/platform/plugins",
    operation_id = "listPlugins",
    responses((status = 200, body = Vec<PluginView>))
)]
pub(super) async fn list_plugins(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
) -> ApiResult<Json<Vec<PluginView>>> {
    let parts = cx.parts().list(&caller.scope()).await?;
    let plugins = parts.into_iter();
    let plugins = plugins.filter(|part| part.manifest.kind == PartKind::Plugin);
    shown(&cx, &caller.0, plugins.collect()).await.map(Json)
}

/// Switches a plugin on or off for the workspace. Its settings and its account stay.
#[utoipa::path(
    patch,
    path = "/v1/platform/plugins/{id}",
    operation_id = "switchPlugin",
    params(("id" = String, Path, description = "The id of the plugin.")),
    request_body = SwitchPart,
    responses((status = 200, body = PluginView))
)]
pub(super) async fn switch_plugin(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<String>,
    Body(asked): Body<SwitchPart>,
) -> ApiResult<Json<PluginView>> {
    let plugin = plugin(&cx, &caller, &id).await?;
    change::switch_plugin(&cx, &caller.0, &plugin, asked.on).await?;
    as_it_is_now(&cx, &caller, &id).await
}

/// Saves every setting of a plugin. One that is missing goes back to its default.
#[utoipa::path(
    put,
    path = "/v1/platform/plugins/{id}/settings",
    operation_id = "savePluginSettings",
    params(("id" = String, Path, description = "The id of the plugin.")),
    request_body = SaveSettings,
    responses((status = 200, body = PluginView))
)]
pub(super) async fn save_plugin_settings(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<String>,
    Body(asked): Body<SaveSettings>,
) -> ApiResult<Json<PluginView>> {
    let plugin = plugin(&cx, &caller, &id).await?;
    change::save_settings(&cx, &caller.0, &plugin, asked.settings).await?;
    as_it_is_now(&cx, &caller, &id).await
}

/// Saves fields of the account of a plugin. One that is not named keeps its value, and null empties one.
#[utoipa::path(
    patch,
    path = "/v1/platform/plugins/{id}/account",
    operation_id = "savePluginAccount",
    params(("id" = String, Path, description = "The id of the plugin.")),
    request_body = SaveAccount,
    responses((status = 200, body = PluginView))
)]
pub(super) async fn save_plugin_account(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<String>,
    Body(asked): Body<SaveAccount>,
) -> ApiResult<Json<PluginView>> {
    let plugin = plugin(&cx, &caller, &id).await?;
    change::save_account(&cx, &caller.0, &plugin, secrets(asked.fields)).await?;
    as_it_is_now(&cx, &caller, &id).await
}

/// Removes the account of a plugin.
#[utoipa::path(
    delete,
    path = "/v1/platform/plugins/{id}/account",
    operation_id = "removePluginAccount",
    params(("id" = String, Path, description = "The id of the plugin.")),
    responses((status = 200, body = PluginView))
)]
pub(super) async fn remove_plugin_account(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<String>,
) -> ApiResult<Json<PluginView>> {
    let plugin = plugin(&cx, &caller, &id).await?;
    change::remove_account(&cx, &caller.0, &plugin).await?;
    as_it_is_now(&cx, &caller, &id).await
}

/// Adds an account of a plugin beside the first one, such as the account of another client.
///
/// Each one has a label, and a module that reads with one of them names it by its id. A field that is not named stays
/// empty.
#[utoipa::path(
    post,
    path = "/v1/platform/plugins/{id}/accounts",
    operation_id = "addPluginAccount",
    params(("id" = String, Path, description = "The id of the plugin.")),
    request_body = SaveMoreAccount,
    responses((status = 200, body = PluginView))
)]
pub(super) async fn add_plugin_account(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path(id): Path<String>,
    Body(asked): Body<SaveMoreAccount>,
) -> ApiResult<Json<PluginView>> {
    let plugin = plugin(&cx, &caller, &id).await?;
    let account = cx.ids().next();
    let fields = secrets(asked.fields);
    let named = (account, asked.label.as_str());
    change::save_more_account(&cx, &caller.0, &plugin, named, fields).await?;
    as_it_is_now(&cx, &caller, &id).await
}

/// Saves the label and fields of an account of a plugin beside the first one
///
/// A field that is not named keeps its value, and null empties one.
#[utoipa::path(
    patch,
    path = "/v1/platform/plugins/{id}/accounts/{accountId}",
    operation_id = "savePluginMoreAccount",
    params(
        ("id" = String, Path, description = "The id of the plugin."),
        ("accountId" = Uuid, Path, description = "The account, as the plugin lists it.")
    ),
    request_body = SaveMoreAccount,
    responses((status = 200, body = PluginView))
)]
pub(super) async fn save_plugin_more_account(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path((id, account)): Path<(String, Uuid)>,
    Body(asked): Body<SaveMoreAccount>,
) -> ApiResult<Json<PluginView>> {
    let plugin = plugin(&cx, &caller, &id).await?;
    if !plugin.more_accounts.iter().any(|more| more.id == account) {
        return Err(Problem::not_found("Account was not found.").into());
    }
    let fields = secrets(asked.fields);
    let named = (account, asked.label.as_str());
    change::save_more_account(&cx, &caller.0, &plugin, named, fields).await?;
    as_it_is_now(&cx, &caller, &id).await
}

/// Removes an account of a plugin saved beside the first one
///
/// What a module read with it stays, and the module can no longer reach the plugin with it.
#[utoipa::path(
    delete,
    path = "/v1/platform/plugins/{id}/accounts/{accountId}",
    operation_id = "removePluginMoreAccount",
    params(
        ("id" = String, Path, description = "The id of the plugin."),
        ("accountId" = Uuid, Path, description = "The account, as the plugin lists it.")
    ),
    responses((status = 200, body = PluginView))
)]
pub(super) async fn remove_plugin_more_account(
    State(cx): State<ModuleContext>,
    caller: SignedIn,
    Path((id, account)): Path<(String, Uuid)>,
) -> ApiResult<Json<PluginView>> {
    let plugin = plugin(&cx, &caller, &id).await?;
    change::remove_more_account(&cx, &caller.0, &plugin, account).await?;
    as_it_is_now(&cx, &caller, &id).await
}

fn secrets(fields: BTreeMap<String, Option<String>>) -> BTreeMap<String, Option<Secret>> {
    let fields = fields.into_iter();
    fields
        .map(|(name, value)| (name, value.map(Secret::new)))
        .collect()
}

async fn plugin(cx: &ModuleContext, caller: &SignedIn, id: &str) -> ApiResult<PartView> {
    change::part(cx, &caller.scope(), PartKind::Plugin, id).await
}

async fn as_it_is_now(
    cx: &ModuleContext,
    caller: &SignedIn,
    id: &str,
) -> ApiResult<Json<PluginView>> {
    let plugin = plugin(cx, caller, id).await?;
    let checks = checks::all(&cx.txn(&caller.scope()).await?).await?;
    Ok(Json(one(&caller.0, &plugin, checks.get(id))))
}

async fn shown(
    cx: &ModuleContext,
    caller: &Principal,
    plugins: Vec<PartView>,
) -> ApiResult<Vec<PluginView>> {
    let checks = checks::all(&cx.txn(&TenantScope::of(caller)).await?).await?;
    let plugins = plugins.iter();
    let shown = plugins.map(|plugin| one(caller, plugin, checks.get(plugin.manifest.id.as_str())));
    Ok(shown.collect())
}

fn one(caller: &Principal, plugin: &PartView, check: Option<&checks::Model>) -> PluginView {
    let may_change = decide(
        &AccessRule::owners(),
        true,
        Some(caller),
        &Grants::default(),
    );
    if may_change.is_ok() {
        PluginView::for_owner(plugin, check)
    } else {
        PluginView::for_everybody(plugin, check)
    }
}
