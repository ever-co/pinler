// SPDX-License-Identifier: Apache-2.0
//! The one address a browser talks to: the app, the pages of the modules, and below `/api/` what their scripts call.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::header::CACHE_CONTROL;
use axum::http::request::Parts;
use axum::http::{HeaderValue, Uri};
use axum::middleware::from_fn;
use axum::response::{IntoResponse, Response};
use axum::{Json, Router, routing};
use ever_pinler_auth::LocalOwner;
use ever_pinler_http::{ApiResult, AppAddress, FromBrowser, Operations, no_operation};
use tower::ServiceExt as _;

use crate::boot::BootSources;
use crate::files::AppFiles;
use crate::key_session::{KeySessions, open_demo_session, open_key_session};
use crate::policy::set_content_policy;
use crate::session::{end_session, let_in};
use crate::workspace::{choose_workspace, list_choices};

const NEVER_KEEP: HeaderValue = HeaderValue::from_static("no-store");

/// What the app host is made of.
#[derive(Debug)]
pub struct FrontDoor {
    /// The built app. Without it the addresses of the app answer 404.
    pub files: Option<AppFiles>,
    /// The pages the modules write themselves. They stand before the addresses of the app.
    pub pages: Router,
    /// The API, as programs reach it.
    pub api: Router,
    /// The operations of the API. A path below `/api/` that one of them declares reaches the API as it is.
    pub operations: Operations,
    /// Where the app is reached.
    pub address: AppAddress,
    /// What the app is told first.
    pub boot: BootSources,
    /// The one owner, on an installation for a single person.
    pub local_owner: Option<Arc<LocalOwner>>,
    /// Opens a workspace with a pasted key. Absent where nobody signs in with a key.
    pub key_sessions: Option<KeySessions>,
}

/// What the handlers of this host work with.
#[derive(Debug)]
pub(crate) struct Shared {
    pub address: AppAddress,
    /// The API, which signs an account out and lists the workspaces of one.
    pub api: Router,
    pub boot: BootSources,
    pub source_offer: bool,
    pub local_owner: Option<Arc<LocalOwner>>,
    pub key_sessions: Option<KeySessions>,
}

#[derive(Debug, Clone)]
struct Inside {
    shared: Arc<Shared>,
    api: Router,
    operations: Arc<Operations>,
    own: Router,
    app: Router,
}

impl FrontDoor {
    /// The routes of the app host.
    pub fn into_router(self) -> Router {
        let source_offer = self.files.as_ref().is_some_and(AppFiles::offer_source);
        let shared = Arc::new(Shared {
            address: self.address,
            api: self.api.clone(),
            boot: self.boot,
            source_offer,
            local_owner: self.local_owner,
            key_sessions: self.key_sessions,
        });
        let app = match self.files {
            Some(files) => self.pages.fallback_service(files.into_router(&shared)),
            None => self.pages.fallback(no_operation),
        };
        let inside = Inside {
            api: self.api,
            operations: Arc::new(self.operations),
            own: own_routes(&shared),
            app: app.layer(from_fn(set_content_policy)),
            shared,
        };
        Router::new().fallback(choose).with_state(inside)
    }
}

/// What a browser calls that is no operation of the API.
fn own_routes(shared: &Arc<Shared>) -> Router {
    Router::new()
        .route("/launch/{launch}", routing::get(let_in))
        .route("/api/boot", routing::get(read_boot))
        .route(
            "/api/session",
            routing::post(open_key_session).delete(end_session),
        )
        .route("/api/demo-session", routing::post(open_demo_session))
        .route(
            "/api/workspace",
            routing::get(list_choices).post(choose_workspace),
        )
        .fallback(no_operation)
        .method_not_allowed_fallback(no_operation)
        .with_state(shared.clone())
}

async fn choose(State(inside): State<Inside>, request: Request) -> Response {
    let (mut parts, body) = request.into_parts();
    FromBrowser::mark(&mut parts, &inside.shared.address);
    let path = parts.uri.path();
    let first = path.split('/').nth(1).unwrap_or_default();
    let launches = first == "launch" && inside.shared.local_owner.is_some();
    let below_api = first == "api";
    if !below_api && !launches {
        return ask(inside.app, Request::from_parts(parts, body)).await;
    }
    let router = if below_api {
        api_or_own(inside, &mut parts)
    } else {
        inside.own
    };
    let mut answer = ask(router, Request::from_parts(parts, body)).await;
    answer.headers_mut().insert(CACHE_CONTROL, NEVER_KEEP);
    answer
}

/// Where a call below `/api/` goes: to an operation the API declares at this very path, to the one of an address
/// under `/api/v1/`, or else to a route of this host.
fn api_or_own(inside: Inside, parts: &mut Parts) -> Router {
    if inside.operations.answers(&parts.method, parts.uri.path()) {
        return inside.api;
    }
    let Some(operation) = operation_of(&parts.uri) else {
        return inside.own;
    };
    parts.uri = operation;
    inside.api
}

/// The address of the operation in the API: `/api/v1/runs?limit=5` is `/v1/runs?limit=5`.
fn operation_of(uri: &Uri) -> Option<Uri> {
    let address = uri.path_and_query()?.as_str().strip_prefix("/api")?;
    if !address.starts_with("/v1/") {
        return None;
    }
    address.parse().ok()
}

async fn ask(router: Router, request: Request) -> Response {
    match router.oneshot(request).await {
        Ok(answer) => answer,
        Err(never) => match never {},
    }
}

async fn read_boot(State(shared): State<Arc<Shared>>, request: Request) -> ApiResult<Response> {
    let (parts, _) = request.into_parts();
    let told = shared.boot.read(&parts, shared.source_offer).await?;
    Ok((told.forgotten(), Json(told.boot)).into_response())
}
