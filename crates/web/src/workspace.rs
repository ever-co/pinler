// SPDX-License-Identifier: Apache-2.0
//! Which workspace this browser works in: the list a person chooses from, and the choice. The choice stands in a cookie
//! and is a wish only: the guard of the API looks up with every call whether the person is still a member.

use std::sync::Arc;

use axum::body::to_bytes;
use axum::extract::{Request, State};
use axum::http::header::SET_COOKIE;
use axum::http::request::Parts;
use axum::http::{HeaderValue, Method, StatusCode};
use axum::response::{AppendHeaders, IntoResponse as _, Response};
use axum::{Json, Router};
use ever_pinler_auth::{NOT_A_MEMBER, chosen_workspace, keep_workspace, reconnect};
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiError, ApiResult, wrong_origin};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tower::ServiceExt as _;

use crate::door::Shared;
use crate::session::{NO_WORKSPACE, for_the_account, holds_an_account};

/// Where the API says who is signed in, and which workspaces they are in.
const SESSION: &str = "/v1/auth/session";
const WORKSPACES: &str = "/v1/workspaces";
/// The longest body of a choice.
const LONGEST_CHOICE: usize = 1024;
/// The longest list that is read. A person with more than a thousand workspaces fits.
const LONGEST_LIST: usize = 1024 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SignedIn {
    user_id: String,
}

/// A workspace of the person, as the API lists it.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    tenant: String,
    role: String,
    owner_name: Option<String>,
    owner_email: Option<String>,
}

/// What the switcher shows.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Choices {
    user_id: String,
    current: String,
    workspaces: Vec<Listed>,
    /// The browser named a workspace the person is not in, and forgets it with this answer.
    cleared: bool,
}

/// The workspaces of the person, their own first, and the one this browser works in.
pub(crate) async fn list_choices(
    State(shared): State<Arc<Shared>>,
    request: Request,
) -> ApiResult<Response> {
    let (parts, _) = request.into_parts();
    if !holds_an_account(&parts.headers) {
        let sentence = "Sign in with your account to see your workspaces.";
        return Err(Problem::unauthorized(sentence).into());
    }
    let person: SignedIn = ask(&shared.api, &parts, SESSION).await?;
    let workspaces = workspaces_of(&shared.api, &parts).await?;
    let own = workspaces.first().ok_or_else(not_loaded)?;
    let chosen = chosen_workspace(&parts.headers);
    let found = chosen.as_ref().and_then(|name| place_of(&workspaces, name));
    let cleared = chosen.is_some() && found.is_none();
    let current = found.map_or(own, |place| &workspaces[place]);
    let choices = Choices {
        user_id: person.user_id,
        current: current.tenant.clone(),
        workspaces,
        cleared,
    };
    let forgets = AppendHeaders(cleared.then_some((SET_COOKIE, NO_WORKSPACE)));
    Ok((forgets, Json(choices)).into_response())
}

/// Works in another workspace of the person from now on. Their own needs no cookie.
pub(crate) async fn choose_workspace(
    State(shared): State<Arc<Shared>>,
    request: Request,
) -> ApiResult<Response> {
    let (parts, body) = request.into_parts();
    if !shared.address.sent_it(&parts.headers) {
        return Err(wrong_origin());
    }
    if !holds_an_account(&parts.headers) {
        let sentence = "Sign in with your account to switch workspaces.";
        return Err(Problem::unauthorized(sentence).into());
    }
    let sent = to_bytes(body, LONGEST_CHOICE).await.ok();
    let chosen = sent.and_then(|sent| named_in(&sent));
    let chosen = chosen.ok_or_else(|| Problem::bad_request("Choose one of your workspaces."))?;
    let workspaces = workspaces_of(&shared.api, &parts).await?;
    let place = place_of(&workspaces, &chosen).ok_or_else(|| {
        Problem::forbidden(NOT_A_MEMBER, "You are not a member of this workspace.")
    })?;
    let cookie = if place == 0 {
        NO_WORKSPACE
    } else {
        let kept = keep_workspace(&chosen, shared.address.is_encrypted());
        HeaderValue::try_from(kept).map_err(|_| not_loaded())?
    };
    let answer = Json(json!({ "current": chosen.as_str() }));
    Ok((AppendHeaders([(SET_COOKIE, cookie)]), answer).into_response())
}

/// The workspace the body names, when it is the name of one.
fn named_in(sent: &[u8]) -> Option<WorkspaceName> {
    let body: Value = serde_json::from_slice(sent).ok()?;
    let name = body.get("tenant")?.as_str()?;
    WorkspaceName::parse(name).ok()
}

fn place_of(workspaces: &[Listed], name: &WorkspaceName) -> Option<usize> {
    let mut each = workspaces.iter();
    each.position(|one| one.tenant == name.as_str())
}

/// Asks without the workspace the browser chose, so that one the person left cannot refuse the list.
async fn workspaces_of(api: &Router, asked: &Parts) -> ApiResult<Vec<Listed>> {
    ask(api, asked, WORKSPACES).await
}

async fn ask<T: DeserializeOwned>(api: &Router, asked: &Parts, path: &'static str) -> ApiResult<T> {
    let request = for_the_account(asked, Method::GET, path);
    let answer = match api.clone().oneshot(request).await {
        Ok(answer) => answer,
        Err(never) => match never {},
    };
    if answer.status() == StatusCode::UNAUTHORIZED {
        return Err(reconnect().into());
    }
    if !answer.status().is_success() {
        return Err(not_loaded());
    }
    let body = to_bytes(answer.into_body(), LONGEST_LIST).await;
    let body = body.map_err(|_| not_loaded())?;
    serde_json::from_slice(&body).map_err(|_| not_loaded())
}

fn not_loaded() -> ApiError {
    let sentence = "Your workspaces could not be loaded. Try again.";
    Problem::new(502, "workspaces_unavailable", sentence).into()
}
