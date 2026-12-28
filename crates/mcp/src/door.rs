// SPDX-License-Identifier: Apache-2.0
//! The door: the checks of a request in the order of the old server, before any message is read.

use std::sync::Arc;

use axum::Json;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use ever_pinler_auth::native::WORKSPACE_HEADER;
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::principal::Principal;
use ever_pinler_http::{ApiError, RateClass, came_too_slowly};
use ever_pinler_module_api::AgentTool;
use http_body_util::{BodyExt as _, Limited};
use serde_json::{Value, json};

use crate::ToolServer;
use crate::answer::{plain, refused};
use crate::protocol::Messages;

/// The largest body the door reads.
const LONGEST_BODY: usize = 2 * 1024 * 1024;

/// `GET /health`; any other method there is not found.
pub(crate) async fn health(method: Method) -> Response {
    if method == Method::GET || method == Method::HEAD {
        return Json(json!({ "status": "ok" })).into_response();
    }
    StatusCode::NOT_FOUND.into_response()
}

/// Everything sent to `/mcp`.
pub(crate) async fn answer(State(server): State<Arc<ToolServer>>, request: Request) -> Response {
    match server.through_the_door(request).await {
        Ok((caller, parts, messages, tools)) => {
            server.reply(&caller, &parts, messages, &tools).await
        }
        Err(refusal) => refusal,
    }
}

/// Who calls, the request, its messages and the tools the caller may use.
type Admitted<'a> = (Principal, Parts, Value, Vec<&'a AgentTool>);

impl ToolServer {
    async fn through_the_door(&self, request: Request) -> Result<Admitted<'_>, Response> {
        if request.method() != Method::POST {
            return Err(not_allowed());
        }
        let (mut parts, body) = request.into_parts();
        // A key names its own workspace; an agent chooses none, and cookies count for nothing here.
        parts.headers.remove(WORKSPACE_HEADER);
        parts.headers.remove(header::COOKIE);
        let message = read(body).await?;
        self.origin_is_trusted(&parts.headers)?;
        let (caller, tools) = self.caller(&parts).await?;
        accepts_both(&parts.headers)?;
        sends_json(&parts.headers)?;
        Ok((caller, parts, message, tools))
    }

    fn origin_is_trusted(&self, headers: &HeaderMap) -> Result<(), Response> {
        let Some(origin) = headers.get(header::ORIGIN) else {
            return Ok(());
        };
        let trusted = self
            .origins
            .iter()
            .any(|one| one.as_bytes() == origin.as_bytes());
        trusted
            .then_some(())
            .ok_or_else(|| plain(StatusCode::FORBIDDEN))
    }

    /// Who calls. The scheme is written `Bearer ` and nothing else, and the credential goes to the provider of the API.
    async fn caller(&self, parts: &Parts) -> Result<(Principal, Vec<&AgentTool>), Response> {
        let sent = parts.headers.get(header::AUTHORIZATION);
        let is_bearer = sent.is_some_and(|value| value.as_bytes().starts_with(b"Bearer "));
        if !is_bearer {
            return Err(unauthorized());
        }
        match self
            .provider
            .resolve(parts, &CredentialNeed::Required)
            .await
        {
            Ok(Some(caller)) => self.allowed_something(caller, parts).await,
            Err(problem) if problem.status >= 500 => Err(plain(StatusCode::BAD_GATEWAY)),
            Ok(None) | Err(_) => Err(unauthorized()),
        }
    }

    /// A caller that may use no tool at all is refused at the door. Every request counts against the limit of the
    /// caller, as every check of a key did for the old server.
    async fn allowed_something(
        &self,
        caller: Principal,
        parts: &Parts,
    ) -> Result<(Principal, Vec<&AgentTool>), Response> {
        if self
            .guard
            .take(RateClass::Standard, &caller, parts)
            .is_err()
        {
            return Err(plain(StatusCode::BAD_GATEWAY));
        }
        let seen = self.visible(&caller).await;
        let seen = seen.map_err(|error: ApiError| {
            tracing::error!(error = ?error, "the tools of a caller could not be listed");
            plain(StatusCode::BAD_GATEWAY)
        })?;
        if seen.is_empty() {
            return Err(plain(StatusCode::FORBIDDEN));
        }
        Ok((caller, seen))
    }
}

/// The body as one JSON object or list. An empty body counts as an empty object, as for the old server.
async fn read(body: Body) -> Result<Value, Response> {
    let collected = Limited::new(body, LONGEST_BODY).collect().await;
    let collected = collected.map_err(|error| {
        let status = if came_too_slowly(error.as_ref()) {
            StatusCode::REQUEST_TIMEOUT
        } else {
            StatusCode::PAYLOAD_TOO_LARGE
        };
        status.into_response()
    })?;
    let bytes = collected.to_bytes();
    if bytes.iter().all(u8::is_ascii_whitespace) {
        return Ok(json!({}));
    }
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(value @ (Value::Object(_) | Value::Array(_))) => Ok(value),
        _ => Err(StatusCode::BAD_REQUEST.into_response()),
    }
}

fn not_allowed() -> Response {
    let mut answer = plain(StatusCode::METHOD_NOT_ALLOWED);
    let only = HeaderValue::from_static("POST");
    answer.headers_mut().insert(header::ALLOW, only);
    answer
}

fn unauthorized() -> Response {
    let mut answer = plain(StatusCode::UNAUTHORIZED);
    let challenge = HeaderValue::from_static("Bearer");
    answer
        .headers_mut()
        .insert(header::WWW_AUTHENTICATE, challenge);
    answer
}

/// Both kinds of answer, each written out: `*/*` is not enough.
fn accepts_both(headers: &HeaderMap) -> Result<(), Response> {
    let accept = headers
        .get(header::ACCEPT)
        .and_then(|value| value.to_str().ok());
    let accept = accept.unwrap_or_default();
    if accept.contains("application/json") && accept.contains("text/event-stream") {
        return Ok(());
    }
    let words = "Not Acceptable: Client must accept both application/json and text/event-stream";
    Err(refused(StatusCode::NOT_ACCEPTABLE, -32000, words))
}

fn sends_json(headers: &HeaderMap) -> Result<(), Response> {
    let kind = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok());
    if kind.is_some_and(|kind| kind.contains("application/json")) {
        return Ok(());
    }
    let words = "Unsupported Media Type: Content-Type must be application/json";
    Err(refused(StatusCode::UNSUPPORTED_MEDIA_TYPE, -32000, words))
}

impl ToolServer {
    async fn reply(
        &self,
        caller: &Principal,
        parts: &Parts,
        message: Value,
        tools: &[&AgentTool],
    ) -> Response {
        match Messages::read(message, &parts.headers) {
            Ok(messages) => messages.answer(self, caller, parts, tools).await,
            Err(refusal) => refusal,
        }
    }
}
