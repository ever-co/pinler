// SPDX-License-Identifier: Apache-2.0
//! The GitHub account that sends the approved entries of a workspace. A person pastes a classic token; it is checked
//! with GitHub before it is kept, so a token GitHub refuses never replaces one that works. No tool ever takes it.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::contract::{CallError, Failure, Nothing};
use ever_pinler_core::name::{PartId, ToolName};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_destination_api::Method;
use ever_pinler_http::{ApiError, ApiResult, Body};
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote, ToolPolicy};
use ever_pinler_source_control_api::{Identity, SourceControl};
use ever_pinler_vault::{SealedFor, VaultError};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::build::{host_failed, no_source, source_part};
use crate::connection::{self, Connection, LOGIN, TOKEN};
use crate::ways::sender;

/// What the demo says instead of keeping an account, as before.
pub(crate) const NOT_IN_DEMO: &str = "The demo cannot store provider keys or connect accounts. Open your own workspace to connect a provider.";
/// What a visitor without an account reads: "Sign up to connect a provider."
pub(crate) const FOR_ACCOUNTS: &str = "connect a provider";
/// What the seal that tells whether accounts can be kept is for. Nothing sealed with it is kept.
const STORAGE_CHECK: SealedFor = SealedFor::installation("submissions.storage-check");

pub(crate) fn get_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("get_github_connection"))
        .no_outside_text()
        .description("Read which GitHub account, if any, sends this workspace's approved entries. A person connects it in the workspace under Workspace providers; an agent never handles the token.")
        .hints(ToolHints::reads())
}

pub(crate) fn connect_tool() -> ToolPolicy {
    ToolPolicy::exempt(
        "A person pastes their GitHub token in the workspace. An agent never handles it.",
    )
}

pub(crate) fn disconnect_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(true).idempotent(true);
    ToolNote::new(ToolName::from_static("disconnect_github"))
        .no_outside_text()
        .description("Forget the GitHub account connected to this workspace. Entries already sent stay open on GitHub.")
        .hints(hints.open_world(false))
}

/// The token to connect.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = GitHubConnectionInput)]
pub(crate) struct TokenInput {
    /// A classic token with the public_repo scope.
    #[schema(
        min_length = 20,
        max_length = 255,
        pattern = "^[A-Za-z0-9_]+$",
        extensions(("x-message" = json!("Paste the token exactly as GitHub shows it.")))
    )]
    token: String,
}

/// The GitHub account of the workspace. The token is never in it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = GitHubConnection)]
pub(crate) struct ConnectionView {
    /// Whether an account is connected.
    connected: bool,
    /// The account GitHub named for the token.
    #[schema(required = true)]
    login: Option<String>,
    /// When it was connected.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    connected_at: Option<OffsetDateTime>,
    /// Whether this installation can keep an account: without its sealing key it cannot.
    storage_available: bool,
    /// Why Pinler sends no entries for this workspace now, with or without an account, or nothing when it does. Entries
    /// then go out from the person's agent or by hand, and those already sent are looked after as before.
    #[schema(required = true)]
    sending_off: Option<String>,
}

/// Read which GitHub account sends this workspace's approved entries
#[utoipa::path(
    get,
    path = "/v1/github-connection",
    operation_id = "getGitHubConnection",
    tag = "Submissions",
    responses((status = 200, description = "The GitHub account of the workspace.", body = ConnectionView))
)]
pub(crate) async fn get_github_connection(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
) -> ApiResult<Json<ConnectionView>> {
    let scope = TenantScope::of(&caller);
    let part = source_part(&cx, &scope).await;
    view(&cx, &caller, &part).await
}

/// Connect a GitHub account with a classic token
///
/// The token needs the public_repo scope. It is checked with GitHub, sealed and never returned.
#[utoipa::path(
    put,
    path = "/v1/github-connection",
    operation_id = "connectGitHub",
    tag = "Submissions",
    request_body = TokenInput,
    responses((status = 200, description = "The GitHub account of the workspace.", body = ConnectionView))
)]
pub(crate) async fn connect_github(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Body(input): Body<TokenInput>,
) -> ApiResult<Json<ConnectionView>> {
    connection::checked_token(&input.token)?;
    let scope = TenantScope::of(&caller);
    let part = source_part(&cx, &scope).await;
    let token = Secret::new(input.token);
    let identity = identify(&cx, &caller, &part, &token).await?;
    connection::may_send(&identity)?;
    let fields = BTreeMap::from([
        (TOKEN.to_owned(), Some(token)),
        (LOGIN.to_owned(), Some(Secret::new(identity.login))),
    ]);
    let txn = cx.txn(&scope).await?;
    cx.parts().save_account(&txn, &part, fields).await?;
    txn.commit().await?;
    view(&cx, &caller, &part).await
}

/// Forget the connected GitHub account
#[utoipa::path(
    delete,
    path = "/v1/github-connection",
    operation_id = "disconnectGitHub",
    tag = "Submissions",
    responses((status = 200, description = "The GitHub account of the workspace.", body = ConnectionView))
)]
pub(crate) async fn disconnect_github(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
) -> ApiResult<Json<ConnectionView>> {
    let scope = TenantScope::of(&caller);
    let part = source_part(&cx, &scope).await;
    if saved_account(&cx, &scope, &part).await?.is_some() {
        let txn = cx.txn(&scope).await?;
        cx.parts().remove_account(&txn, &part).await?;
        txn.commit().await?;
    }
    view(&cx, &caller, &part).await
}

/// The account GitHub names for a token that is not saved yet.
async fn identify(
    cx: &ModuleContext,
    caller: &Principal,
    part: &PartId,
    token: &Secret,
) -> ApiResult<Identity> {
    let tried = BTreeMap::from([(TOKEN.to_owned(), Some(token.clone()))]);
    let scope = TenantScope::of(caller);
    let source = cx
        .connected_with::<dyn SourceControl>(&scope, part, tried)
        .await;
    let source = source.map_err(unavailable)?;
    let call = cx.call(&caller.workspace);
    source
        .identify(&call, Nothing {})
        .await
        .map_err(identify_failed)
}

/// A token GitHub refuses is the person's to fix; anything else failed on the way.
fn identify_failed(error: CallError) -> ApiError {
    if error.kind != Failure::Halt {
        return host_failed(error);
    }
    let log = format!("{}: {}", error.code, error.log);
    let Some(sentence) = error.person else {
        return ApiError::internal(log);
    };
    ApiError::from(Problem::bad_request(sentence)).log(log)
}

fn unavailable(why: Unavailable) -> ApiError {
    match why {
        Unavailable::Failed(log) => ApiError::internal(log),
        Unavailable::NotInstalled | Unavailable::SwitchedOff | Unavailable::NotConnected => {
            no_source()
        }
    }
}

/// What the workspace saved for the source-control plugin.
async fn saved_account(
    cx: &ModuleContext,
    scope: &TenantScope,
    part: &PartId,
) -> ApiResult<Option<Connection>> {
    let views = cx.parts().list(scope).await?;
    let mut views = views.into_iter();
    let found = views.find(|view| &view.manifest.id == part);
    Ok(found.and_then(|view| Connection::of(view.account.as_ref())))
}

async fn view(
    cx: &ModuleContext,
    caller: &Principal,
    part: &PartId,
) -> ApiResult<Json<ConnectionView>> {
    let scope = TenantScope::of(caller);
    let connection = saved_account(cx, &scope, part).await?;
    let connected = connection.is_some();
    let connection = connection.unwrap_or_default();
    let call = cx.call(&caller.workspace);
    let sending_off = sender(cx, &scope, &call, Method::GithubPullRequest).await;
    Ok(Json(ConnectionView {
        connected,
        login: connection.login,
        connected_at: connection.connected_at,
        storage_available: can_keep_accounts(cx),
        sending_off: sending_off.err().map(str::to_owned),
    }))
}

/// Whether the installation has a key to seal accounts with.
fn can_keep_accounts(cx: &ModuleContext) -> bool {
    let sealed = cx.vault().seal(&STORAGE_CHECK, &Secret::new(String::new()));
    !matches!(sealed, Err(VaultError::NoKey))
}
