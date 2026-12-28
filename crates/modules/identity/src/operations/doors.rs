// SPDX-License-Identifier: Apache-2.0
//! What a browser asks before and after somebody comes in: the ways to sign in, the demo, the session, and the start
//! without an account.

use axum::body::Bytes;
use axum::extract::State;
use axum::http::header::{AUTHORIZATION, CACHE_CONTROL, ORIGIN};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse as _, Response};
use axum::{Extension, Json};
use ever_pinler_auth::derive::DerivedKeys;
use ever_pinler_auth::settings::VisitorLimits;
use ever_pinler_db::DbErr;
use ever_pinler_http::{
    ApiError, ApiResult, ClientAddress, FromBrowser, ModuleRouter, routes, with_headers,
};
use ever_pinler_identity_api::{BrowserCookies, PersonKind, SESSION_COOKIE, foreign_origin};
use ever_pinler_module_api::ModuleContext;
use url::Url;

use super::{IN_A_BROWSER, PRIVATE, own_checks};
use crate::answers::with_cookies;
use crate::refusals::{
    no_demo, no_session, start_failed, store_is_down as store_is_down_problem, visitors_are_off,
};
use crate::sessions::Client;
use crate::settings::IdentitySettings;
use crate::start::{self, Started, Starting};
use crate::views::{
    ChallengeView, DemoView, MethodsView, SessionView, VisitorStartInput, VisitorStartView,
};
use crate::{cookies, sessions, surface};

/// The network of a request that came with no address: only tests send one.
const NO_NETWORK: &str = "127.0.0.1";

/// How a program names a session in its `Authorization` header.
const SESSION_SCHEME: &str = "PinlerSession ";

fn store_is_down(error: ever_pinler_db::DbErr) -> ApiError {
    ApiError::from(store_is_down_problem()).log(error)
}

const FOR_A_VISITOR: &str = "A visitor opens a workspace from the website in a browser. An agent uses a workspace key instead.";

pub(super) fn router() -> ModuleRouter<ModuleContext> {
    let not_kept = [(CACHE_CONTROL, "no-store")];
    ModuleRouter::new()
        .route(
            with_headers(routes!(browser_sign_in_methods), not_kept.clone()),
            own_checks(IN_A_BROWSER),
        )
        .route(
            with_headers(routes!(demo_roles), not_kept.clone()),
            own_checks(
                "Read by the sign-in page of a demo installation, before any workspace is open.",
            ),
        )
        .route(
            with_headers(routes!(browser_workspace_member), not_kept.clone()),
            own_checks(IN_A_BROWSER),
        )
        .route(
            with_headers(routes!(start_anonymous_challenge), not_kept),
            own_checks(FOR_A_VISITOR),
        )
        .route(
            with_headers(routes!(start_anonymous_workspace), PRIVATE),
            own_checks(FOR_A_VISITOR),
        )
}

/// Read the configured browser sign-in methods
#[utoipa::path(
    get,
    path = "/v1/auth/methods",
    operation_id = "browserSignInMethods",
    responses((status = 200, description = "Public methods available on this installation.", body = MethodsView))
)]
async fn browser_sign_in_methods(State(cx): State<ModuleContext>) -> Json<MethodsView> {
    let settings = IdentitySettings::of(&cx);
    Json(MethodsView::of(&settings.offer.methods))
}

/// Read the roles a visitor can open on a demo installation
///
/// Answers only where `PINLER_DEMO` is true. Each role opens its own workspace of invented research data, which is replaced
/// every `resetHours` hours.
#[utoipa::path(
    get,
    path = "/v1/demo",
    operation_id = "demoRoles",
    responses((status = 200, description = "Roles of this demo installation.", body = DemoView))
)]
async fn demo_roles(State(cx): State<ModuleContext>) -> ApiResult<Json<DemoView>> {
    let settings = IdentitySettings::of(&cx);
    let Some(demo) = settings.offer.demo.as_ref() else {
        return Err(no_demo().into());
    };
    Ok(Json(DemoView::of(demo)))
}

/// Read the active browser account and its workspace assignment
#[utoipa::path(
    get,
    path = "/v1/auth/session",
    operation_id = "browserWorkspaceMember",
    responses((status = 200, description = "Current account and tenant identifiers.", body = SessionView))
)]
async fn browser_workspace_member(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    browser: Option<Extension<FromBrowser>>,
) -> ApiResult<Json<SessionView>> {
    let settings = IdentitySettings::of(&cx);
    let keys = settings.keys.as_ref();
    let keys = keys.filter(|_| settings.offer.methods.any());
    let value = session_value(&headers, browser.is_some(), settings.is_encrypted);
    let digest = value
        .zip(keys)
        .and_then(|(value, keys)| keys.session_digest(&value));
    let Some(digest) = digest else {
        return Err(no_session().into());
    };
    let txn = cx.db().plain_txn().await.map_err(store_is_down)?;
    let found = sessions::find(&txn, &settings.bindings, &digest).await;
    let found = found.map_err(store_is_down)?;
    let now = cx.now();
    let found = found.filter(|session| sessions::lives_at(session, now));
    let view = found.and_then(|session| SessionView::of(&session));
    view.map(Json).ok_or_else(|| no_session().into())
}

/// The session a program names in its `Authorization` header, or else, for a page of the web app, the one of its
/// cookie.
fn session_value(headers: &HeaderMap, from_the_app: bool, encrypted: bool) -> Option<String> {
    let named = headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok());
    let named = named.and_then(|text| text.strip_prefix(SESSION_SCHEME));
    if let Some(named) = named {
        let named = BrowserCookies(format!("{SESSION_COOKIE}={named}"));
        return named.session(false).map(str::to_owned);
    }
    let cookies = from_the_app.then(|| cookies::sent(headers));
    let value = cookies
        .as_ref()
        .and_then(|cookies| cookies.session(encrypted));
    value.map(str::to_owned)
}

/// Read a short computation the browser solves before opening a workspace without an account
#[utoipa::path(
    get,
    path = "/api/auth/anonymous",
    operation_id = "startAnonymousChallenge",
    responses((
        status = 200,
        description = "A signed challenge that expires after five minutes, and the number of leading zero bits its proof needs.",
        body = ChallengeView
    ))
)]
async fn start_anonymous_challenge(
    State(cx): State<ModuleContext>,
) -> ApiResult<Json<ChallengeView>> {
    let settings = IdentitySettings::of(&cx);
    let Some(door) = VisitorDoor::of(&cx, &settings) else {
        return Err(visitors_are_off().into());
    };
    let mut random = [0_u8; 16];
    getrandom::fill(&mut random).map_err(|error| ApiError::from(start_failed()).log(error))?;
    let challenge = start::calculation(door.keys, cx.now(), random);
    Ok(Json(ChallengeView::of(challenge, door.limits.proof_bits)))
}

/// Open a workspace without an account
///
/// Signs the browser in as a visitor whose workspace lasts seven days. Signing in or signing up in the same browser moves
/// the visitor's projects into the account. Visitors use only providers that need no keys, start at most ten runs and three
/// projects, and audit at most ten pages per run.
#[utoipa::path(
    post,
    path = "/api/auth/anonymous",
    operation_id = "startAnonymousWorkspace",
    request_body = VisitorStartInput,
    responses(
        (status = 200, description = "The browser already has a session. Nothing was created.", body = VisitorStartView),
        (
            status = 201,
            description = "The visitor's session cookie is set. The body carries the workspace's expiry.",
            body = VisitorStartView
        )
    )
)]
async fn start_anonymous_workspace(
    State(cx): State<ModuleContext>,
    headers: HeaderMap,
    address: Option<Extension<ClientAddress>>,
    sent: Bytes,
) -> ApiResult<Response> {
    surface::parsed_as_before(&headers, &sent)?;
    let settings = IdentitySettings::of(&cx);
    let Some(door) = VisitorDoor::of(&cx, &settings) else {
        return Err(visitors_are_off().into());
    };
    let origin = headers.get(ORIGIN).and_then(|value| value.to_str().ok());
    if origin != Some(door.public.origin().ascii_serialization().as_str()) {
        return Err(foreign_origin().into());
    }
    let members = start::members(&headers, &sent)?;
    if has_a_session(&cx, &settings, &headers).await {
        return Ok((StatusCode::CREATED, Json(VisitorStartView::existing())).into_response());
    }
    let now = cx.now();
    let random = start::solved(door.keys, door.limits.proof_bits, &members, now)?;
    let address = address.map(|Extension(address)| address);
    let network = address.map_or_else(|| NO_NETWORK.to_owned(), ClientAddress::network);
    let client = Client::of(&headers, address);
    let starting = Starting {
        keys: door.keys,
        limits: door.limits,
        network: &network,
        random,
        client: &client,
    };
    let started = open_workspace(&cx, starting).await?;
    let cookies = cookies::of_session(&started.opened, settings.is_encrypted);
    let view = VisitorStartView::created(started.ends_at);
    Ok(with_cookies(cookies, (StatusCode::CREATED, Json(view))))
}

/// The keys and limits of a start, where visitors may start and the address of the app is known.
struct VisitorDoor<'a> {
    keys: &'a DerivedKeys,
    limits: VisitorLimits,
    public: Url,
}

impl<'a> VisitorDoor<'a> {
    fn of(cx: &ModuleContext, settings: &'a IdentitySettings) -> Option<Self> {
        let keys = settings.keys.as_ref()?;
        let limits = settings.visitors?;
        let public = cx.public_url()?.clone();
        Some(Self {
            keys,
            limits,
            public,
        })
    }
}

/// Whether the browser has a session of a person with a proven address or of a visitor. One that cannot be read counts
/// as none.
async fn has_a_session(
    cx: &ModuleContext,
    settings: &IdentitySettings,
    headers: &HeaderMap,
) -> bool {
    let cookies = cookies::sent(headers);
    let value = cookies.session(settings.is_encrypted);
    let keys = settings.keys.as_ref();
    let digest = value
        .zip(keys)
        .and_then(|(value, keys)| keys.session_digest(value));
    let Some(digest) = digest else {
        return false;
    };
    let Ok(txn) = cx.db().plain_txn().await else {
        return false;
    };
    let found = sessions::find(&txn, &settings.bindings, &digest).await;
    let now = cx.now();
    let found = found.ok().flatten();
    let found = found.filter(|session| sessions::lives_at(session, now));
    found.is_some_and(|session| {
        let is_visitor = matches!(session.person.kind, PersonKind::Visitor { .. });
        session.person.is_proven() || is_visitor
    })
}

/// The start in one transaction. One that stops halfway leaves nothing behind.
async fn open_workspace(cx: &ModuleContext, starting: Starting<'_>) -> ApiResult<Started> {
    let failed = |error: DbErr| ApiError::from(start_failed()).log(error);
    let txn = cx.db().plain_txn().await.map_err(failed)?;
    let started = start::start(&txn, cx, starting).await.map_err(failed)?;
    let started = started?;
    txn.commit().await.map_err(failed)?;
    Ok(started)
}
