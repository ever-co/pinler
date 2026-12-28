// SPDX-License-Identifier: Apache-2.0
//! A refusal that comes from the framework and not from a handler is plain text or has no text at all. A client reads
//! problems, so it becomes one.

use axum::body::Body;
use axum::extract::Request;
use axum::http::header::{CONTENT_ENCODING, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiError, body_too_large};
use http_body_util::{BodyExt as _, Limited};

/// The longest sentence that is read. The framework writes one line.
const LONGEST: usize = 4096;
const PLAIN: HeaderValue = HeaderValue::from_static("text/plain; charset=utf-8");

pub(crate) async fn explain_plain_refusals(request: Request, next: Next) -> Response {
    let packed = request.headers().get(CONTENT_ENCODING).cloned();
    let answer = next.run(request).await;
    let status = answer.status();
    if status == StatusCode::UNSUPPORTED_MEDIA_TYPE && !answer.headers().contains_key(CONTENT_TYPE)
    {
        return unknown_packing(packed.as_ref()).into_response();
    }
    let refused = status.is_client_error() || status.is_server_error();
    if !refused || !is_plain(answer.headers()) {
        return answer;
    }
    let (parts, body) = answer.into_parts();
    let sentence = read(body).await.unwrap_or_default();
    let mut explained = problem(status.as_u16(), sentence).into_response();
    explained.extensions_mut().extend(parts.extensions);
    explained
}

/// A body that is compressed in a way the server does not know.
fn unknown_packing(packed: Option<&HeaderValue>) -> ApiError {
    let packed = packed.and_then(|packed| packed.to_str().ok());
    let packed = packed.unwrap_or_default().to_lowercase();
    let sentence = format!("unsupported content encoding \"{packed}\"");
    Problem::new(415, "unsupported_media_type", sentence).into()
}

fn is_plain(headers: &HeaderMap) -> bool {
    headers.get(CONTENT_TYPE) == Some(&PLAIN)
}

async fn read(body: Body) -> Option<String> {
    let read = Limited::new(body, LONGEST).collect().await.ok()?;
    String::from_utf8(read.to_bytes().to_vec()).ok()
}

fn problem(status: u16, sentence: String) -> ApiError {
    match status {
        400 | 422 => Problem::bad_request(sentence).into(),
        404 => Problem::not_found(sentence).into(),
        413 => body_too_large(),
        415 => Problem::new(415, "unsupported_media_type", sentence).into(),
        500.. => ApiError::internal(sentence),
        _ => Problem::new(status, "refused", sentence).into(),
    }
}
