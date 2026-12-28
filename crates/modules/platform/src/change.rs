// SPDX-License-Identifier: Apache-2.0
//! A change of a part: what is written, and who is told.

use std::collections::BTreeMap;

use ever_pinler_core::name::{ModuleId, PartId, PluginId};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::TenantTxn;
use ever_pinler_events::{AuditEntry, Door};
use ever_pinler_http::{ApiError, ApiResult};
use ever_pinler_module_api::{ModuleContext, PartRefusal, PartView};
use ever_pinler_platform_api::{ModuleSwitched, PluginChange, PluginConfigured};
use ever_pinler_plugin_api::manifest::PartKind;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::{MODULE_SWITCHED, PLUGIN_CONFIGURED, checks};

/// Finds a part as its workspace sees it. The id of a plugin finds no module, and the other way round.
pub(crate) async fn part(
    cx: &ModuleContext,
    scope: &TenantScope,
    kind: PartKind,
    id: &str,
) -> ApiResult<PartView> {
    let parts = cx.parts().list(scope).await?;
    let mut parts = parts.into_iter();
    let found = parts.find(|part| part.manifest.kind == kind && part.manifest.id.as_str() == id);
    found.ok_or_else(|| PartRefusal::Unknown.into())
}

/// Switches a module. One that is in that state already is left alone.
pub(crate) async fn switch_module(
    cx: &ModuleContext,
    caller: &Principal,
    module: &PartView,
    on: bool,
) -> ApiResult<()> {
    if module.on == on {
        return Ok(());
    }
    let id = &module.manifest.id;
    let txn = cx.txn(&TenantScope::of(caller)).await?;
    cx.parts().switch(&txn, id, on).await?;
    let switched = ModuleSwitched {
        module: ModuleId::parse(id.as_str()).map_err(ApiError::internal)?,
        on,
    };
    cx.events().emit(&txn, &switched).await?;
    let entry = AuditEntry::by_caller(MODULE_SWITCHED, caller, Door::Api)
        .detail("module", id.as_str())
        .detail("on", on);
    cx.audit().write(&txn, entry).await?;
    txn.commit().await?;
    Ok(())
}

/// Switches a plugin. One that is in that state already is left alone.
pub(crate) async fn switch_plugin(
    cx: &ModuleContext,
    caller: &Principal,
    plugin: &PartView,
    on: bool,
) -> ApiResult<()> {
    if plugin.on == on {
        return Ok(());
    }
    let id = &plugin.manifest.id;
    let txn = cx.txn(&TenantScope::of(caller)).await?;
    cx.parts().switch(&txn, id, on).await?;
    let change = PluginChange::switched(on);
    tell(cx, &txn, caller, (id, None), change, Vec::new()).await?;
    txn.commit().await?;
    Ok(())
}

/// Saves every setting of a plugin, and lets the service behind it check them.
pub(crate) async fn save_settings(
    cx: &ModuleContext,
    caller: &Principal,
    plugin: &PartView,
    settings: Map<String, Value>,
) -> ApiResult<()> {
    let id = &plugin.manifest.id;
    let names = settings.keys().cloned().collect();
    let txn = cx.txn(&TenantScope::of(caller)).await?;
    cx.parts().set(&txn, id, settings).await?;
    begin_check(cx, &txn, id).await?;
    tell(
        cx,
        &txn,
        caller,
        (id, None),
        PluginChange::SettingsSaved,
        names,
    )
    .await?;
    txn.commit().await?;
    Ok(())
}

/// Saves fields of the account of a plugin, and lets the service behind it check them.
pub(crate) async fn save_account(
    cx: &ModuleContext,
    caller: &Principal,
    plugin: &PartView,
    fields: BTreeMap<String, Option<Secret>>,
) -> ApiResult<()> {
    let id = &plugin.manifest.id;
    let names = fields.keys().cloned().collect();
    let txn = cx.txn(&TenantScope::of(caller)).await?;
    cx.parts().save_account(&txn, id, fields).await?;
    begin_check(cx, &txn, id).await?;
    tell(
        cx,
        &txn,
        caller,
        (id, None),
        PluginChange::AccountSaved,
        names,
    )
    .await?;
    txn.commit().await?;
    Ok(())
}

/// Removes the account of a plugin, and what was found about it.
pub(crate) async fn remove_account(
    cx: &ModuleContext,
    caller: &Principal,
    plugin: &PartView,
) -> ApiResult<()> {
    if plugin.account.is_none() {
        return Ok(());
    }
    let id = &plugin.manifest.id;
    let txn = cx.txn(&TenantScope::of(caller)).await?;
    cx.parts().remove_account(&txn, id).await?;
    checks::forget(&txn, id).await?;
    let change = PluginChange::AccountRemoved;
    tell(cx, &txn, caller, (id, None), change, Vec::new()).await?;
    txn.commit().await?;
    Ok(())
}

/// Saves an account of a plugin beside the first one: a new one, or a new label and new fields for the one with this
/// id. The check of a plugin covers its first account, so this one is tried where a module uses it.
pub(crate) async fn save_more_account(
    cx: &ModuleContext,
    caller: &Principal,
    plugin: &PartView,
    (account, label): (Uuid, &str),
    fields: BTreeMap<String, Option<Secret>>,
) -> ApiResult<()> {
    let id = &plugin.manifest.id;
    let names = fields.keys().cloned().collect();
    let txn = cx.txn(&TenantScope::of(caller)).await?;
    let parts = cx.parts();
    parts
        .save_more_account(&txn, id, account, label, fields)
        .await?;
    let change = PluginChange::AccountSaved;
    tell(cx, &txn, caller, (id, Some(account)), change, names).await?;
    txn.commit().await?;
    Ok(())
}

/// Removes an account of a plugin saved beside the first one.
pub(crate) async fn remove_more_account(
    cx: &ModuleContext,
    caller: &Principal,
    plugin: &PartView,
    account: Uuid,
) -> ApiResult<()> {
    if !plugin.more_accounts.iter().any(|more| more.id == account) {
        return Ok(());
    }
    let id = &plugin.manifest.id;
    let txn = cx.txn(&TenantScope::of(caller)).await?;
    cx.parts().remove_more_account(&txn, id, account).await?;
    let change = PluginChange::AccountRemoved;
    tell(cx, &txn, caller, (id, Some(account)), change, Vec::new()).await?;
    txn.commit().await?;
    Ok(())
}

async fn begin_check(cx: &ModuleContext, txn: &TenantTxn, plugin: &PartId) -> ApiResult<()> {
    let check = cx.ids().next();
    checks::begin(txn, plugin, check, cx.now()).await?;
    cx.jobs().add(txn, checks::job::for_check(check)).await?;
    Ok(())
}

/// Sends the event and writes the entry, with the id of the account when it is one beside the first. `fields` are
/// names, and neither of the two ever holds a value.
async fn tell(
    cx: &ModuleContext,
    txn: &TenantTxn,
    caller: &Principal,
    (plugin, account): (&PartId, Option<Uuid>),
    change: PluginChange,
    fields: Vec<String>,
) -> ApiResult<()> {
    let configured = PluginConfigured {
        plugin: PluginId::parse(plugin.as_str()).map_err(ApiError::internal)?,
        change,
    };
    cx.events().emit(txn, &configured).await?;
    let change = serde_json::to_value(change).map_err(ApiError::internal)?;
    let mut entry = AuditEntry::by_caller(PLUGIN_CONFIGURED, caller, Door::Api)
        .detail("plugin", plugin.as_str())
        .detail("change", change);
    if !fields.is_empty() {
        entry = entry.detail("fields", fields);
    }
    if let Some(account) = account {
        entry = entry.detail("account", account.to_string());
    }
    cx.audit().write(txn, entry).await?;
    Ok(())
}
