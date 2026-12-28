// SPDX-License-Identifier: Apache-2.0
//! Signing in with the account of another server, and the methods of a person.

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse as _, Response};
use axum::{Extension, Json};
use ever_pinler_http::{ApiResult, ClientAddress, ModuleRouter, Path, routes, with_headers};
use ever_pinler_identity_api::{no_verified_account, unreadable_body};
use ever_pinler_module_api::ModuleContext;
use serde_json::{Map, Value, json};

use super::{PRIVATE, in_a_browser};
use crate::answers::see_other;
use crate::checks::Members;
use crate::methods;
use crate::outside::{self, Asking};
use crate::sessions::{self, Client};
use crate::surface::{self, Admitted, Asked, Open};
use crate::views::{
    DisconnectInput, DoneView, MethodView, NavigationView, ProviderConnectInput,
    ProviderSignInInput,
};

/// The members a request to take a way in away may carry.
const UNLINK_MEMBERS: [&str; 1] = ["accountId"];
/// The members a start at a provider may carry.
const START_MEMBERS: [&str; 5] = [
    "provider",
    "callbackURL",
    "errorCallbackURL",
    "disableRedirect",
    "additionalParams",
];
/// The members a start of a connection may carry.
const CONNECT_MEMBERS: [&str; 4] = [
    "provider",
    "callbackURL",
    "errorCallbackURL",
    "disableRedirect",
];
/// The providers whose return has an address here.
const RETURNING: [&str; 5] = ["ever-id", "google", "github", "facebook", "linkedin"];
/// Where a browser goes after a start that names no address.
const HOME: &str = "/";

pub(super) fn router() -> ModuleRouter<ModuleContext> {
    ModuleRouter::new()
        .route(
            with_headers(routes!(start_browser_provider), PRIVATE),
            in_a_browser(),
        )
        .route(
            with_headers(routes!(finish_browser_provider), PRIVATE),
            in_a_browser(),
        )
        .route(
            with_headers(routes!(browser_sign_in_error), PRIVATE),
            in_a_browser(),
        )
        .route(
            with_headers(routes!(list_browser_accounts), PRIVATE),
            in_a_browser(),
        )
        .route(
            with_headers(routes!(connect_browser_provider), PRIVATE),
            in_a_browser(),
        )
        .route(
            with_headers(routes!(disconnect_browser_provider), PRIVATE),
            in_a_browser(),
        )
}

/// Start provider sign-in
#[utoipa::path(
    post,
    path = "/api/auth/sign-in/social",
    operation_id = "startBrowserProvider",
    request_body = ProviderSignInInput,
    responses((status = 200, description = "The address of the provider.", body = NavigationView))
)]
async fn start_browser_provider(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    address: Option<Extension<ClientAddress>>,
    sent: Bytes,
) -> ApiResult<Response> {
    let asked = Asked::new(&cx, "/sign-in/social", &headers, address);
    let admitted = asked.change(&sent, &START_MEMBERS).await?;
    let body = Members::of_body(&admitted.body);
    let provider = body.text("provider")?;
    let registration = registration(&admitted.body, provider)?;
    let asking = Asking {
        provider,
        return_to: body.optional_text("callbackURL")?.unwrap_or(HOME),
        error_to: body.optional_text("errorCallbackURL")?,
        redirect: !body.optional_flag("disableRedirect")?.unwrap_or(false),
        registration,
        person: None,
    };
    outside::start(&cx, &admitted, asking).await
}

/// Whether the person wants a new account at Ever ID. Nothing else a browser says reaches the address of a provider.
fn registration(body: &Map<String, Value>, provider: &str) -> ApiResult<bool> {
    let Some(params) = body.get("additionalParams") else {
        return Ok(false);
    };
    let is_create = *params == json!({"prompt": "create"});
    if provider != "ever-id" || !is_create {
        return Err(unreadable_body().into());
    }
    Ok(true)
}

/// Complete the registered provider callback
///
/// The provider adds what it likes to the address. None of it is refused for being unknown.
#[utoipa::path(
    get,
    path = "/api/auth/callback/{provider}",
    operation_id = "finishBrowserProvider",
    params(("provider" = String, Path, description = "The provider, by its id.")),
    responses(
        (status = 302, description = "Return to the requested workspace or the sign-in error route."),
        (status = 303, description = "Continue to the public app origin.")
    )
)]
async fn finish_browser_provider(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    address: Option<Extension<ClientAddress>>,
    Path(provider): Path<String>,
    uri: Uri,
) -> ApiResult<Response> {
    if !RETURNING.contains(&provider.as_str()) {
        return Ok(not_found());
    }
    let path = format!("/callback/{provider}");
    let asked = Asked::new(&cx, &path, &headers, address);
    let admitted = asked.read().await?;
    if !outside::is_open(&admitted.settings.offer.methods, &provider) {
        return Ok(not_found());
    }
    let client = Client::of(&headers, asked.address);
    outside::finish(&cx, &admitted, &headers, client, &provider, uri.query()).await
}

/// The answer of the old server to an address it did not have.
fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "Not Found").into_response()
}

/// Return to the sign-in screen
#[utoipa::path(
    get,
    path = "/api/auth/error",
    operation_id = "browserSignInError",
    responses(
        (status = 302, description = "Open the sign-in screen."),
        (status = 303, description = "Continue to the public app origin.")
    )
)]
async fn browser_sign_in_error(State(cx): State<ModuleContext>) -> ApiResult<Response> {
    let public = surface::open(&cx)?.public;
    let start = public.origin().ascii_serialization();
    Ok(see_other(&format!("{start}/?authError=1")))
}

/// List the signed-in user's connected methods
///
/// Needs the session of a browser whose person has proven their address.
#[utoipa::path(
    get,
    path = "/api/auth/list-accounts",
    operation_id = "listBrowserAccounts",
    responses((status = 200, description = "Owned methods and whether each may be disconnected.", body = Vec<MethodView>))
)]
async fn list_browser_accounts(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<MethodView>>> {
    let Open { settings, public } = surface::open(&cx)?;
    let admitted = Admitted {
        body: Map::new(),
        settings,
        public,
        sent_session: None,
    };
    let person = admitted.person(&cx, &headers, false).await?;
    let txn = cx.db().plain_txn().await?;
    let methods = methods::of_person(&txn, person).await?;
    let described = methods::described(methods, &admitted.settings.offer.methods);
    Ok(Json(described.iter().map(MethodView::of).collect()))
}

/// Connect a provider to the current verified account
///
/// Needs a session that began less than 15 minutes ago.
#[utoipa::path(
    post,
    path = "/api/auth/link-social",
    operation_id = "connectBrowserProvider",
    request_body = ProviderConnectInput,
    responses((status = 200, description = "Authorization URL for the selected provider.", body = NavigationView))
)]
async fn connect_browser_provider(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    address: Option<Extension<ClientAddress>>,
    sent: Bytes,
) -> ApiResult<Response> {
    let asked = Asked::new(&cx, "/link-social", &headers, address);
    let admitted = asked.change(&sent, &CONNECT_MEMBERS).await?;
    let person = admitted.person(&cx, &headers, true).await?;
    let session = session_of(&cx, &admitted).await?;
    let body = Members::of_body(&admitted.body);
    let asking = Asking {
        provider: body.text("provider")?,
        return_to: body.optional_text("callbackURL")?.unwrap_or(HOME),
        error_to: body.optional_text("errorCallbackURL")?,
        redirect: !body.optional_flag("disableRedirect")?.unwrap_or(false),
        registration: false,
        person: Some((person, session)),
    };
    outside::start(&cx, &admitted, asking).await
}

/// The id of the session the browser sent.
async fn session_of(cx: &ModuleContext, admitted: &Admitted) -> ApiResult<uuid::Uuid> {
    let value = admitted.sent_session.as_deref();
    let keys = admitted.settings.keys.as_ref();
    let Some((value, keys)) = value.zip(keys) else {
        return Err(no_verified_account().into());
    };
    let txn = cx.db().plain_txn().await?;
    let id = sessions::id_of(&txn, keys, value).await?;
    id.ok_or_else(|| no_verified_account().into())
}

/// Disconnect an owned federated sign-in method
///
/// Needs a session that began less than 15 minutes ago. One usable method always stays.
#[utoipa::path(
    post,
    path = "/api/auth/unlink-account",
    operation_id = "disconnectBrowserProvider",
    request_body = DisconnectInput,
    responses((status = 200, description = "Disconnected.", body = DoneView))
)]
async fn disconnect_browser_provider(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    address: Option<Extension<ClientAddress>>,
    sent: Bytes,
) -> ApiResult<Json<DoneView>> {
    let asked = Asked::new(&cx, "/unlink-account", &headers, address);
    let admitted = asked.checked(&sent, &UNLINK_MEMBERS)?;
    let person = admitted.person(&cx, &headers, true).await?;
    let id = methods::checked_id(admitted.body.get("accountId"))?;
    let open = &admitted.settings.offer.methods;
    let txn = cx.db().plain_txn().await?;
    methods::disconnect(&txn, person, id, open).await??;
    txn.commit().await?;
    Ok(Json(DoneView::done()))
}
