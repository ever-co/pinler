// SPDX-License-Identifier: Apache-2.0
//! Keys a person makes for another program.
//!
//! They stand below `/api/auth/` with the rest of an account, and are checked in the order of that surface: whether an
//! account can be used here at all, where the request comes from, its body, the session. Each check has a sentence of its
//! own, so the host is told to check no credential.

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::header::{CACHE_CONTROL, REFERRER_POLICY};
use axum::http::{HeaderMap, StatusCode};
use ever_pinler_core::access::{AccessRule, CredentialNeed};
use ever_pinler_core::id::KeyId;
use ever_pinler_http::{ApiResult, ModuleRouter, OperationPolicy, routes, with_headers};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::ToolPolicy;

use crate::key_views::{
    APPROVAL_MEMBERS, ApprovalInput, IssuedKeyView, KEY_MEMBERS, KeyInput, KeyView,
    REVOCATION_MEMBERS, RevocationInput, days_are_null, is_old_key_id,
};
use crate::refusals::{approval_rules, key_rules, no_key_id};
use crate::service::WorkspacesService;
use crate::surface::{Recent, by_its_rules, parsed_as_before, sign_in_body};
use crate::views::DoneView;

pub(super) fn router() -> ModuleRouter<ModuleContext> {
    let own_checks = AccessRule::signed_in()
        .credential(CredentialNeed::None)
        .browser_too();
    let policy = OperationPolicy::new(own_checks, made_by_people());
    let headers = [
        (CACHE_CONTROL, "no-store"),
        (REFERRER_POLICY, "no-referrer"),
    ];
    ModuleRouter::new()
        .route(
            with_headers(routes!(list_account_integration_keys), headers.clone()),
            policy.clone(),
        )
        .route(
            with_headers(routes!(issue_account_integration_key), headers.clone()),
            policy.clone(),
        )
        .route(
            with_headers(routes!(revoke_account_integration_key), headers.clone()),
            policy.clone(),
        )
        .route(
            with_headers(routes!(set_account_integration_key_approval), headers),
            policy,
        )
}

fn made_by_people() -> ToolPolicy {
    ToolPolicy::exempt(
        "A signed-in person issues and revokes agent keys in the workspace. An agent never mints its own credential.",
    )
}

/// List the verified account's integration keys
///
/// Needs the session of a browser whose person has proven their address.
#[utoipa::path(
    get,
    path = "/api/auth/integration-keys",
    operation_id = "listAccountIntegrationKeys",
    responses((status = 200, description = "Owned keys and expiry information, newest first.", body = Vec<KeyView>))
)]
async fn list_account_integration_keys(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<KeyView>>> {
    let service = WorkspacesService(cx);
    service.accounts_are_on().await?;
    let session = service.signed_in(&headers, Recent::Any).await?;
    let keys = service.keys_of(session.person.id).await?;
    Ok(Json(keys.into_iter().map(KeyView::from).collect()))
}

/// Issue a scoped key for REST and MCP research
///
/// Needs a session that began less than 15 minutes ago.
#[utoipa::path(
    post,
    path = "/api/auth/create-integration-key",
    operation_id = "issueAccountIntegrationKey",
    request_body = KeyInput,
    responses((status = 201, description = "The bearer key is disclosed once.", body = IssuedKeyView))
)]
async fn issue_account_integration_key(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    sent: Bytes,
) -> ApiResult<(StatusCode, Json<IssuedKeyView>)> {
    parsed_as_before(&headers, &sent)?;
    let service = WorkspacesService(cx);
    service.accounts_are_on().await?;
    service.sent_by_the_app(&headers)?;
    let body = sign_in_body(&headers, &sent, &KEY_MEMBERS)?;
    let session = service.signed_in(&headers, Recent::Wanted).await?;
    if days_are_null(&body) {
        return Err(key_rules().into());
    }
    let input: KeyInput = by_its_rules(body).await.map_err(|_| key_rules())?;
    let wanted = input.wanted()?;
    let (made, text) = service.issue_key(&session.person, wanted).await?;
    let issued = IssuedKeyView::new(made, &text);
    Ok((StatusCode::CREATED, Json(issued)))
}

/// Revoke a key issued by the current account
///
/// Needs a session that began less than 15 minutes ago. A key that was revoked before keeps the date of that day.
#[utoipa::path(
    post,
    path = "/api/auth/revoke-integration-key",
    operation_id = "revokeAccountIntegrationKey",
    request_body = RevocationInput,
    responses((status = 200, description = "The key is revoked.", body = DoneView))
)]
async fn revoke_account_integration_key(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    sent: Bytes,
) -> ApiResult<Json<DoneView>> {
    parsed_as_before(&headers, &sent)?;
    let service = WorkspacesService(cx);
    service.accounts_are_on().await?;
    service.sent_by_the_app(&headers)?;
    let body = sign_in_body(&headers, &sent, &REVOCATION_MEMBERS)?;
    let session = service.signed_in(&headers, Recent::Wanted).await?;
    if !is_old_key_id(&body) {
        return Err(no_key_id().into());
    }
    let input: RevocationInput = by_its_rules(body).await.map_err(|_| no_key_id())?;
    service
        .revoke_key(session.person.id, KeyId(input.id))
        .await?;
    Ok(Json(DoneView::DONE))
}

/// Let a key approve, or take that back
///
/// Needs a session that began less than 15 minutes ago. A key without the right prepares, and a person approves. With it
/// the key approves in the name of its owner, and every approval names both.
#[utoipa::path(
    post,
    path = "/api/auth/integration-key-approval",
    operation_id = "setAccountIntegrationKeyApproval",
    request_body = ApprovalInput,
    responses((status = 200, description = "The key as it is now.", body = KeyView))
)]
async fn set_account_integration_key_approval(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    sent: Bytes,
) -> ApiResult<Json<KeyView>> {
    parsed_as_before(&headers, &sent)?;
    let service = WorkspacesService(cx);
    service.accounts_are_on().await?;
    service.sent_by_the_app(&headers)?;
    let body = sign_in_body(&headers, &sent, &APPROVAL_MEMBERS)?;
    let session = service.signed_in(&headers, Recent::Wanted).await?;
    if !is_old_key_id(&body) {
        return Err(no_key_id().into());
    }
    let input: ApprovalInput = by_its_rules(body).await.map_err(|_| approval_rules())?;
    let key = service
        .let_approve(&session.person, KeyId(input.id), input.may_approve)
        .await?;
    Ok(Json(key.into()))
}
