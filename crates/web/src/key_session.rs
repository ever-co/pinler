// SPDX-License-Identifier: Apache-2.0
//! A workspace opened in a browser with a key somebody pasted, or with a role of the public demo. The key is looked up
//! as a call with it would be, then it stays sealed in a cookie for eight hours, under the seal the guard opens it
//! with. The browser then holds that one credential: the cookies of an account and an old choice of workspace go.

use std::fmt;
use std::sync::Arc;

use axum::Json;
use axum::body::to_bytes;
use axum::extract::{Request, State};
use axum::http::HeaderValue;
use axum::http::header::{AUTHORIZATION, SET_COOKIE};
use axum::http::request::Parts;
use axum::response::{AppendHeaders, IntoResponse as _, Response};
use ever_pinler_auth::{
    CredentialProvider, Guard, KEY_SESSION_COOKIE, KEY_SESSION_LIFETIME, KeySessionSeal,
    SESSION_COOKIES,
};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::secret::Secret;
use ever_pinler_http::{ApiError, ApiResult, ClientAddress, no_operation, wrong_origin};
use serde_json::{Value, json};

use crate::door::Shared;
use crate::session::FORGET_WORKSPACE;

/// The longest body of a request to open a workspace with a key.
const LONGEST_REQUEST: usize = 4096;
/// The longest body of a request to open a role of the demo.
const LONGEST_DEMO_REQUEST: usize = 1024;
/// The fewest characters of a key, counted as a browser counts them.
const SHORTEST_KEY: usize = 32;
/// The most characters of a key.
const LONGEST_KEY: usize = 512;

/// What opens a workspace with a key: the seal of the cookie, which the guard opens it with, the time, the guard
/// that counts the tries, and the keys of the demo's roles.
#[derive(Clone)]
pub struct KeySessions {
    /// Seals the key into its cookie.
    pub seal: Arc<KeySessionSeal>,
    /// When a session starts.
    pub clock: Arc<dyn Clock>,
    /// The guard of the API. Every try at a key counts against the limit of guessing of the network it came from,
    /// together with the guessable operations, so a network that tries many keys waits as it would there.
    pub guard: Guard,
    /// The key of each role of the public demo. Empty where there is no demo.
    pub demo: Vec<DemoKey>,
}

impl fmt::Debug for KeySessions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("KeySessions")
    }
}

/// The key of one role of the public demo. It is sealed into the cookie and never sent to a browser as it is.
#[derive(Clone)]
pub struct DemoKey {
    /// The id of the role, as the sign-in page sends it.
    pub role: String,
    /// The key the guard knows the role by.
    pub key: Secret,
}

impl fmt::Debug for DemoKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("DemoKey").field(&self.role).finish()
    }
}

/// Opens the workspace of a pasted key, in the order the old web app checked: the page, the size of the body, the shape
/// of the key, then the key itself. Before the key is looked up, the try counts against the limit of guessing.
pub(crate) async fn open_key_session(
    State(shared): State<Arc<Shared>>,
    request: Request,
) -> ApiResult<Response> {
    let Some(sessions) = &shared.key_sessions else {
        return Err(no_operation(request).await);
    };
    let (parts, body) = request.into_parts();
    if !shared.address.sent_it(&parts.headers) {
        return Err(wrong_origin());
    }
    let sent = to_bytes(body, LONGEST_REQUEST)
        .await
        .map_err(|_| too_large())?;
    let key = pasted_key(&sent).ok_or_else(invalid_key)?;
    sessions.guard.take_guess(&parts)?;
    check(shared.boot.credentials.as_ref(), &parts, &key).await?;
    opened(&shared, sessions, &key).ok_or_else(unable)
}

/// Opens the workspace of one role of the public demo, in the order the old web app checked: a demo at all, the page,
/// the size of the body, the role, then its key. Whatever fails after the role answers that the demo is unavailable.
pub(crate) async fn open_demo_session(
    State(shared): State<Arc<Shared>>,
    request: Request,
) -> ApiResult<Response> {
    let sessions = shared.key_sessions.as_ref();
    let Some(sessions) = sessions.filter(|sessions| !sessions.demo.is_empty()) else {
        return Err(Problem::not_found("This workspace has no demo.").into());
    };
    let (parts, body) = request.into_parts();
    if !shared.address.sent_it(&parts.headers) {
        return Err(wrong_origin());
    }
    let sent = to_bytes(body, LONGEST_DEMO_REQUEST).await;
    let sent = sent.map_err(|_| demo_too_large())?;
    let role = chosen_role(&sent);
    let chosen = sessions
        .demo
        .iter()
        .find(|one| Some(&one.role) == role.as_ref());
    let Some(chosen) = chosen else {
        return Err(Problem::bad_request("Choose one of the demo roles.").into());
    };
    let checked = check(shared.boot.credentials.as_ref(), &parts, &chosen.key).await;
    checked.map_err(|_| demo_unavailable())?;
    opened(&shared, sessions, &chosen.key).ok_or_else(demo_unavailable)
}

/// The answer that holds the sealed key, and takes the account and the chosen workspace away. None when the key cannot
/// be sealed.
fn opened(shared: &Shared, sessions: &KeySessions, key: &Secret) -> Option<Response> {
    let sealed = sessions.seal.seal(key, sessions.clock.now())?;
    let mut cookies: Vec<_> = SESSION_COOKIES.map(gone).into_iter().collect();
    cookies.push(FORGET_WORKSPACE.to_owned());
    cookies.push(kept(&sealed, shared.address.is_encrypted()));
    let headers = AppendHeaders(cookies.into_iter().map(|cookie| (SET_COOKIE, cookie)));
    Some((headers, Json(json!({ "connected": true }))).into_response())
}

/// The key of the body, when it is a text of 32 to 512 characters on one line.
fn pasted_key(sent: &[u8]) -> Option<Secret> {
    let body: Value = serde_json::from_slice(sent).ok()?;
    let key = body.get("token")?.as_str()?;
    let length = key.encode_utf16().count();
    let fits = (SHORTEST_KEY..=LONGEST_KEY).contains(&length);
    (fits && !key.contains(['\r', '\n'])).then(|| Secret::new(key))
}

/// The role the body names, when it names one with a text.
fn chosen_role(sent: &[u8]) -> Option<String> {
    let body: Value = serde_json::from_slice(sent).ok()?;
    body.get("role")?.as_str().map(str::to_owned)
}

/// Looks the key up as a program that sends it is looked up, from the address the browser called from. Nothing else of
/// the browser goes along: its cookies would name another caller.
async fn check(credentials: &dyn CredentialProvider, asked: &Parts, key: &Secret) -> ApiResult<()> {
    let bearer = HeaderValue::try_from(format!("Bearer {}", key.reveal())).map_err(|_| unable())?;
    let request = Request::post("/api/session").header(AUTHORIZATION, bearer);
    let (mut parts, ()) = request.body(()).map_err(|_| unable())?.into_parts();
    if let Some(address) = asked.extensions.get::<ClientAddress>() {
        parts.extensions.insert(*address);
    }
    match credentials.resolve(&parts, &CredentialNeed::Required).await {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err(rejected()),
        Err(problem) if matches!(problem.status, 401 | 403) => Err(rejected()),
        Err(_) => {
            Err(Problem::unavailable("api_unavailable", "The research API is unavailable.").into())
        }
    }
}

fn rejected() -> ApiError {
    Problem::unauthorized("This access key was rejected.").into()
}

/// The cookie that makes a browser forget the session of an account.
fn gone(name: &str) -> String {
    let secure = if name.starts_with("__Secure-") {
        "; Secure"
    } else {
        ""
    };
    format!("{name}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax{secure}")
}

/// The cookie of the key session.
fn kept(sealed: &str, encrypted: bool) -> String {
    let lasts = KEY_SESSION_LIFETIME.whole_seconds();
    let secure = if encrypted { "; Secure" } else { "" };
    format!(
        "{KEY_SESSION_COOKIE}={sealed}; Path=/; Max-Age={lasts}; HttpOnly; SameSite=Lax{secure}"
    )
}

fn too_large() -> ApiError {
    Problem::new(413, "request_too_large", "Sign-in request too large.").into()
}

fn demo_too_large() -> ApiError {
    Problem::new(413, "request_too_large", "Demo request too large.").into()
}

fn invalid_key() -> ApiError {
    Problem::bad_request("Enter a valid workspace access key.").into()
}

fn unable() -> ApiError {
    let sentence = "Unable to open the workspace. Check the web and API configuration.";
    Problem::unavailable("workspace_unavailable", sentence).into()
}

fn demo_unavailable() -> ApiError {
    let sentence = "The demo is unavailable. Try again in a minute.";
    Problem::unavailable("demo_unavailable", sentence).into()
}
