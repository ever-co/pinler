// SPDX-License-Identifier: Apache-2.0
//! The providers of a workspace and their settings. The host keeps whether each is on and its sealed keys; this module
//! reads and changes them through the host and never holds a key longer than one call.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderName, HeaderValue};
use ever_pinler_auth::SignedIn;
use ever_pinler_core::principal::{Caller, Principal};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_events::{AuditEntry, Door};
use ever_pinler_http::{ApiError, ApiResult, Body, Path};
use ever_pinler_module_api::{ModuleContext, PartView, Unavailable};
use ever_pinler_page_rule_api::opt_in_rules;
use ever_pinler_plugin_api::plugin::Verified;
use ever_pinler_vault::SealedFor;
use ever_pinler_workspaces_api::KeyScope;

use super::views::{
    CheckState, CheckView, ProviderPatch, ProviderPath, ProviderView, SettingsView,
};
use crate::PROVIDER_CHANGED;
use crate::accounts::{self, Kind, first_account, is_listed, kind_of};
use crate::checks::{self, Finding};

/// The longest value of a field, counted as the old API counted: in units of UTF-16.
const LONGEST_VALUE: usize = 16_384;
const SCOPE_HEADER: HeaderName = HeaderName::from_static("x-pinler-integration-scope");
const NOT_FOUND: &str = "Provider was not found.";
const NOTHING_TO_CHANGE: &str = "Provide an activation or credential change.";
const WRONG_VALUES: &str = "The credential changes contain an unsupported field or invalid value.";

/// A listed provider of the workspace, with what it is for.
struct Listed {
    part: PartView,
    kind: Kind,
}

/// Every listed provider among the parts of a workspace: by what it is for, then by name, then by id.
fn listed(parts: Vec<PartView>) -> Vec<Listed> {
    let wanted = parts.into_iter().filter(is_listed);
    let mut found: Vec<Listed> = wanted
        .filter_map(|part| kind_of(&part.manifest).map(|kind| Listed { part, kind }))
        .collect();
    found.sort_by_cached_key(|one| {
        let manifest = &one.part.manifest;
        let name = manifest.title.to_lowercase();
        (one.kind, name, manifest.saved_id().to_owned())
    });
    found
}

/// The provider with this id, as the old list named it.
async fn find(cx: &ModuleContext, scope: &TenantScope, id: &str) -> ApiResult<Listed> {
    let parts = cx.parts().list(scope).await?;
    let mut every = listed(parts).into_iter();
    let found = every.find(|one| one.part.manifest.saved_id() == id);
    found.ok_or_else(|| Problem::not_found(NOT_FOUND).into())
}

/// The grant of an integration key, which the old list told it in a header.
fn grant_of(caller: &Principal) -> Option<&'static str> {
    let Caller::IntegrationKey { scopes, .. } = &caller.caller else {
        return None;
    };
    let researches = scopes.contains(&KeyScope::Research.name());
    Some(if researches { "research" } else { "read" })
}

/// Whether the installation can seal a key: it has a key to seal with.
fn can_seal(cx: &ModuleContext, scope: &TenantScope) -> bool {
    let probe = SealedFor::workspace(scope.workspace(), "connections.probe");
    cx.vault().seal(&probe, &Secret::new("probe")).is_ok()
}

async fn settings_of(
    cx: &ModuleContext,
    scope: &TenantScope,
    listed: &Listed,
) -> ApiResult<SettingsView> {
    let part = &listed.part;
    let provider = ProviderView::of(part, listed.kind, &[]);
    let txn = cx.txn(scope).await?;
    let found = checks::all(&txn).await?;
    txn.rollback().await?;
    let check = match &part.account {
        None => CheckView {
            state: CheckState::None,
            sentence: None,
        },
        Some(saved) => {
            let id = first_account(scope.workspace(), part.manifest.id.as_str());
            let (state, sentence) = accounts::state_of(part.on, saved.saved_at, found.get(&id.0));
            CheckView {
                state: CheckState::from(state),
                sentence,
            }
        }
    };
    let saved = part.account.as_ref();
    let mut stored_keys = saved.map_or_else(Vec::new, |saved| saved.filled.clone());
    stored_keys.sort();
    let values = saved.map_or_else(BTreeMap::new, |saved| {
        saved.shown.clone().into_iter().collect()
    });
    Ok(SettingsView {
        provider_id: provider.id.clone(),
        enabled: part.on,
        configured: part.on && part.configured,
        lacks: part.lacks.clone(),
        configured_at: part.account.as_ref().map(|saved| saved.saved_at),
        credential_fields: provider.credential_fields().to_vec(),
        stored_keys,
        values,
        storage_available: can_seal(cx, scope),
        oauth_available: false,
        takes_account: part.takes_account,
        uses_operators_account: part.uses_operators_account,
        check,
    })
}

async fn settings_now(
    cx: &ModuleContext,
    scope: &TenantScope,
    id: &str,
) -> ApiResult<Json<SettingsView>> {
    let listed = find(cx, scope, id).await?;
    settings_of(cx, scope, &listed).await.map(Json)
}

/// Discover operations and tenant configuration
///
/// Every research provider of the workspace, and every other provider whose keys a workspace can save, with whether it
/// is on and has what it needs.
#[utoipa::path(
    get,
    path = "/v1/providers",
    operation_id = "listProviders",
    responses((
        status = 200,
        description = "Successful response.",
        body = Vec<ProviderView>,
        headers(("X-Pinler-Integration-Scope" = String, description = "Effective grant when authenticated with an account integration key."))
    ))
)]
pub(super) async fn list_providers(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
) -> ApiResult<(HeaderMap, Json<Vec<ProviderView>>)> {
    let scope = TenantScope::of(&caller);
    let parts = cx.parts().list(&scope).await?;
    let on = parts.iter().filter(|part| part.on);
    let rules = opt_in_rules(on.map(|part| part.manifest.as_ref()));
    let every = listed(parts);
    let views = every
        .iter()
        .map(|one| ProviderView::of(&one.part, one.kind, &rules));
    let mut headers = HeaderMap::new();
    if let Some(grant) = grant_of(&caller) {
        headers.insert(SCOPE_HEADER, HeaderValue::from_static(grant));
    }
    Ok((headers, Json(views.collect())))
}

/// Read tenant provider configuration metadata
#[utoipa::path(
    get,
    path = "/v1/providers/{providerId}/settings",
    operation_id = "getProviderSettings",
    params(ProviderPath),
    responses((status = 200, description = "Successful response.", body = SettingsView))
)]
pub(super) async fn get_provider_settings(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(path): Path<ProviderPath>,
) -> ApiResult<Json<SettingsView>> {
    settings_now(&cx, &TenantScope::of(&caller), &path.provider_id).await
}

/// Whether a value may be saved: not blank, not too long, no control character.
fn is_fit(value: &str) -> bool {
    let length = value.encode_utf16().count();
    let has_control = value.chars().any(|one| one < ' ' || one == '\u{7f}');
    !value.trim().is_empty() && length <= LONGEST_VALUE && !has_control
}

/// The fields of a change, checked against the fields of the provider.
fn checked_fields(
    provider: &ProviderView,
    asked: BTreeMap<String, Option<String>>,
) -> ApiResult<BTreeMap<String, Option<Secret>>> {
    let known = provider.credential_fields();
    let is_known = |name: &str| known.iter().any(|field| field.name() == name);
    let mut fields = BTreeMap::new();
    for (name, value) in asked {
        let fits = value.as_deref().is_none_or(is_fit);
        if !is_known(&name) || !fits {
            return Err(Problem::bad_request(WRONG_VALUES).into());
        }
        fields.insert(name, value.map(Secret::new));
    }
    Ok(fields)
}

fn audit(caller: &Principal, id: &str, what: &str) -> AuditEntry {
    AuditEntry::by_caller(PROVIDER_CHANGED, caller, Door::Api)
        .detail("provider", id)
        .detail("change", what)
}

/// Change active state or credential fields
///
/// Fields that are not named keep their value, and null removes one. A secret is written and never read back.
#[utoipa::path(
    patch,
    path = "/v1/providers/{providerId}/settings",
    operation_id = "patchProviderSettings",
    params(ProviderPath),
    request_body = ProviderPatch,
    responses((status = 200, description = "Successful response.", body = SettingsView))
)]
pub(super) async fn patch_provider_settings(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(path): Path<ProviderPath>,
    Body(asked): Body<ProviderPatch>,
) -> ApiResult<Json<SettingsView>> {
    let scope = TenantScope::of(&caller);
    let listed = find(&cx, &scope, &path.provider_id).await?;
    let asked_fields = asked.credentials.unwrap_or_default();
    if asked.enabled.is_none() && asked_fields.is_empty() {
        return Err(Problem::bad_request(NOTHING_TO_CHANGE).into());
    }
    let provider = ProviderView::of(&listed.part, listed.kind, &[]);
    let fields = checked_fields(&provider, asked_fields)?;
    let names: Vec<String> = fields.keys().cloned().collect();
    let part = &listed.part.manifest.id;
    let txn = cx.txn(&scope).await?;
    if let Some(on) = asked.enabled.filter(|on| *on != listed.part.on) {
        cx.parts().switch(&txn, part, on).await?;
        let entry = audit(&caller, &provider.id, "switched").detail("on", on);
        cx.audit().write(&txn, entry).await?;
    }
    if !fields.is_empty() {
        cx.parts().save_account(&txn, part, fields).await?;
        let entry = audit(&caller, &provider.id, "keys saved").detail("fields", names);
        cx.audit().write(&txn, entry).await?;
    }
    txn.commit().await?;
    settings_now(&cx, &scope, &path.provider_id).await
}

/// Disable a tenant connection and forget its stored credentials
///
/// Clears the local grant, cancels an outstanding authorization attempt and disables access to deployment defaults.
#[utoipa::path(
    delete,
    path = "/v1/providers/{providerId}/settings",
    operation_id = "disconnectProvider",
    params(ProviderPath),
    responses((status = 200, description = "Successful response.", body = SettingsView))
)]
pub(super) async fn disconnect_provider(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(path): Path<ProviderPath>,
) -> ApiResult<Json<SettingsView>> {
    let scope = TenantScope::of(&caller);
    let listed = find(&cx, &scope, &path.provider_id).await?;
    let part = &listed.part.manifest.id;
    let txn = cx.txn(&scope).await?;
    if listed.part.account.is_some() {
        cx.parts().remove_account(&txn, part).await?;
    }
    if listed.part.on {
        cx.parts().switch(&txn, part, false).await?;
    }
    checks::forget(&txn, part.as_str()).await?;
    let id = listed.part.manifest.saved_id();
    cx.audit()
        .write(&txn, audit(&caller, id, "disconnected"))
        .await?;
    txn.commit().await?;
    settings_now(&cx, &scope, &path.provider_id).await
}

fn not_checked(why: &Unavailable) -> ApiError {
    match why {
        Unavailable::NotInstalled => Problem::not_found(NOT_FOUND).into(),
        Unavailable::SwitchedOff => turned_off(),
        Unavailable::NotConnected => no_keys(),
        Unavailable::Failed(_) => {
            let sentence = "The service of this provider did not answer. Try again later.";
            ApiError::from(Problem::new(502, "provider_unreachable", sentence)).log(why)
        }
    }
}

fn turned_off() -> ApiError {
    let sentence = "This provider is turned off for this workspace. Turn it on to check its keys.";
    Problem::conflict("provider_off", sentence).into()
}

fn no_keys() -> ApiError {
    let sentence = "Save the keys of this provider before checking them.";
    Problem::conflict("no_account", sentence).into()
}

/// Check the saved keys of a provider
///
/// Asks the service of the provider whether the keys this workspace saved work. What it says is kept with the account
/// until the keys are saved again. The service's own words are never kept: they could hold a key.
#[utoipa::path(
    post,
    path = "/v1/providers/{providerId}/check",
    operation_id = "checkProvider",
    params(ProviderPath),
    responses((status = 200, description = "The settings, with what the service said.", body = SettingsView))
)]
pub(super) async fn check_provider(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(path): Path<ProviderPath>,
) -> ApiResult<Json<SettingsView>> {
    let scope = TenantScope::of(&caller);
    let listed = find(&cx, &scope, &path.provider_id).await?;
    if !listed.part.on {
        return Err(turned_off());
    }
    if listed.part.account.is_none() {
        return Err(no_keys());
    }
    let part = &listed.part.manifest.id;
    let finding = match cx.verify(&scope, part).await {
        Ok(Verified::Works { .. }) => Finding::Works,
        Ok(Verified::Refused { sentence }) => Finding::Refused(sentence),
        Ok(Verified::NotSupported) => {
            let sentence = "This provider tells whether its keys work only when it runs.";
            return Err(Problem::conflict("not_checkable", sentence).into());
        }
        Err(why) => return Err(not_checked(&why)),
    };
    let account = first_account(scope.workspace(), part.as_str());
    let txn = cx.txn(&scope).await?;
    checks::record(&txn, account.0, part.as_str(), finding, cx.now()).await?;
    txn.commit().await?;
    settings_now(&cx, &scope, &path.provider_id).await
}

#[cfg(test)]
mod tests {
    use super::is_fit;

    #[test]
    fn a_value_is_not_blank_not_too_long_and_has_no_control_character() {
        assert!(is_fit("key-1"));
        assert!(is_fit(&"a".repeat(16_384)));
        assert!(!is_fit(&"a".repeat(16_385)));
        // One character outside the basic plane counts twice.
        assert!(!is_fit(&"\u{1F600}".repeat(8_193)));
        assert!(is_fit(&"\u{1F600}".repeat(8_192)));
        for wrong in ["", "   ", "a\nb", "a\u{7f}", "\t"] {
            assert!(!is_fit(wrong), "{wrong:?}");
        }
    }
}
