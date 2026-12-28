// SPDX-License-Identifier: Apache-2.0
//! The session of a browser: the launch address of the one owner, and the end of any session. The module that keeps
//! accounts ends the session of an account; the door ends a key session and the owner's itself.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path, Request, State};
use axum::http::header::{CONTENT_TYPE, COOKIE, ORIGIN, SET_COOKIE, USER_AGENT};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, Uri};
use axum::response::{IntoResponse, Redirect, Response};
use axum::{Json, Router};
use ever_pinler_auth::SESSION_COOKIES;
use ever_pinler_http::{ApiResult, ClientAddress, FromBrowser, cookie, wrong_origin};
use serde_json::json;
use tower::ServiceExt as _;

use crate::door::Shared;

/// Makes a browser forget the workspace it chose.
pub(crate) const FORGET_WORKSPACE: &str =
    "pinler_workspace=; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT";
/// The same, as a header.
pub(crate) const NO_WORKSPACE: HeaderValue = HeaderValue::from_static(FORGET_WORKSPACE);

const ENDED: [HeaderValue; 2] = [
    HeaderValue::from_static("pinler_session=; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT"),
    NO_WORKSPACE,
];

/// Where the module that keeps accounts ends the session of one.
const SIGN_OUT: &str = "/api/auth/sign-out";
/// What the old web app asked of that sign-out: back to the app afterwards, and an answer instead of a redirect.
const SIGN_OUT_BODY: &str = r#"{"callbackURL":"/","disableRedirect":true}"#;
/// The marks of the cookies of sign-in, which alone go along to that sign-out.
const SECURE_PREFIX: &str = "__Secure-";
const SIGN_IN_PREFIX: &str = "pinler-id.";

/// Lets the one owner in through an address that works once, and leads to the app either way. The app shows what to do
/// when the address was used or is too old. A question about the address alone does not use it up.
pub(crate) async fn let_in(
    State(shared): State<Arc<Shared>>,
    Path(launch): Path<String>,
    method: Method,
) -> ApiResult<Response> {
    let to_the_app = Redirect::to("/");
    let owner = shared
        .local_owner
        .as_ref()
        .filter(|_| method != Method::HEAD);
    let cookie = owner.map(|owner| owner.let_in(&launch)).transpose()?;
    Ok(match cookie.flatten() {
        Some(cookie) => ([(SET_COOKIE, cookie)], to_the_app).into_response(),
        None => to_the_app.into_response(),
    })
}

/// Ends the session of this browser, of whatever kind. An account is signed out by the module that keeps accounts, and
/// its answer, with the address to open next, is the answer. The key session and the chosen workspace go only when
/// the sign-out worked, as before. A key session ends on the server too, so a copy of its cookie opens nothing.
pub(crate) async fn end_session(
    State(shared): State<Arc<Shared>>,
    request: Request,
) -> ApiResult<Response> {
    let (parts, _) = request.into_parts();
    if !shared.address.sent_it(&parts.headers) {
        return Err(wrong_origin());
    }
    shared.boot.credentials.end_key_session(&parts).await?;
    if let Some(owner) = &shared.local_owner {
        owner.let_out(&parts.headers);
    }
    let mut answer = if holds_an_account(&parts.headers) {
        sign_out(shared.api.clone(), &parts).await
    } else {
        Json(json!({ "connected": false })).into_response()
    };
    if answer.status().is_success() {
        for cookie in ENDED {
            answer.headers_mut().append(SET_COOKIE, cookie);
        }
    }
    Ok(answer)
}

/// Whether the browser holds the session of an account, which wins over a key session wherever a cookie is read.
pub(crate) fn holds_an_account(headers: &HeaderMap) -> bool {
    let sent = |name: &&str| cookie(headers, name).is_some_and(|value| !value.is_empty());
    SESSION_COOKIES.iter().any(sent)
}

/// Asks the module that keeps accounts to end this one.
async fn sign_out(api: Router, asked: &Parts) -> Response {
    let mut request = for_the_account(asked, Method::POST, SIGN_OUT);
    *request.body_mut() = Body::from(SIGN_OUT_BODY);
    let json = HeaderValue::from_static("application/json");
    request.headers_mut().insert(CONTENT_TYPE, json);
    match api.oneshot(request).await {
        Ok(answer) => answer,
        Err(never) => match never {},
    }
}

/// A question of this host to the API for the account of the browser, as the old web app asked it: with the cookies of
/// sign-in only, the page and the name of the browser, from the network the browser called from.
pub(crate) fn for_the_account(asked: &Parts, method: Method, path: &'static str) -> Request {
    let mut request = Request::new(Body::empty());
    *request.method_mut() = method;
    *request.uri_mut() = Uri::from_static(path);
    let headers = request.headers_mut();
    for name in [ORIGIN, USER_AGENT] {
        if let Some(value) = asked.headers.get(&name) {
            headers.insert(name, value.clone());
        }
    }
    if let Some(cookies) = sign_in_cookies(&asked.headers) {
        headers.insert(COOKIE, cookies);
    }
    let extensions = request.extensions_mut();
    if let Some(browser) = asked.extensions.get::<FromBrowser>() {
        extensions.insert(*browser);
    }
    if let Some(address) = asked.extensions.get::<ClientAddress>() {
        extensions.insert(*address);
    }
    request
}

/// The cookies of sign-in the browser sent, without any other: `pinler-id.<name>`, also with the prefix of an encrypted
/// connection.
fn sign_in_cookies(headers: &HeaderMap) -> Option<HeaderValue> {
    let sent = headers.get_all(COOKIE).into_iter();
    let sent = sent.filter_map(|cookies| cookies.to_str().ok());
    let pairs = sent.flat_map(|cookies| cookies.split(';')).map(str::trim);
    let kept: Vec<&str> = pairs.filter(|pair| is_of_sign_in(pair)).collect();
    if kept.is_empty() {
        return None;
    }
    HeaderValue::from_str(&kept.join("; ")).ok()
}

fn is_of_sign_in(pair: &str) -> bool {
    let Some((name, _)) = pair.split_once('=') else {
        return false;
    };
    let name = name.strip_prefix(SECURE_PREFIX).unwrap_or(name);
    let Some(rest) = name.strip_prefix(SIGN_IN_PREFIX) else {
        return false;
    };
    let allowed =
        |letter: u8| letter.is_ascii_alphanumeric() || matches!(letter, b'_' | b'.' | b'-');
    !rest.is_empty() && rest.bytes().all(allowed)
}
