// SPDX-License-Identifier: Apache-2.0
//! An answer that did not change is not sent again.

use axum::body::{Body, HttpBody as _};
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use http_body_util::BodyExt as _;
use sha2::{Digest as _, Sha256};

/// Marks what a read answers with a digest of it. A client that sends the mark back gets 304 and no body when nothing
/// changed. An answer that is sent piece by piece passes as it is.
pub async fn answer_unchanged(request: Request, next: Next) -> Response {
    let reads = matches!(*request.method(), Method::GET | Method::HEAD);
    let known = known_marks(request.headers());
    let answer = next.run(request).await;
    if !reads || !can_be_marked(&answer) {
        return answer;
    }
    let (mut parts, body) = answer.into_parts();
    let Ok(body) = body.collect().await else {
        return Response::from_parts(parts, Body::empty());
    };
    let body = body.to_bytes();
    let mark = format!("W/\"{:x}-{}\"", body.len(), digest(&body));
    let unchanged = known
        .iter()
        .any(|known| known == "*" || *known == mark[2..]);
    if let Ok(mark) = HeaderValue::from_str(&mark) {
        parts.headers.insert(header::ETAG, mark);
    }
    if unchanged {
        parts.status = StatusCode::NOT_MODIFIED;
        parts.headers.remove(header::CONTENT_TYPE);
        parts.headers.remove(header::CONTENT_LENGTH);
        return Response::from_parts(parts, Body::empty());
    }
    Response::from_parts(parts, Body::from(body))
}

/// The marks the client has. None, when it asks for a fresh answer.
fn known_marks(headers: &HeaderMap) -> Vec<String> {
    if text_of(headers, &header::CACHE_CONTROL).contains("no-cache") {
        return Vec::new();
    }
    let marks = text_of(headers, &header::IF_NONE_MATCH).split(',');
    let marks = marks.map(|mark| mark.trim().trim_start_matches("W/").to_owned());
    marks.filter(|mark| !mark.is_empty()).collect()
}

fn can_be_marked(answer: &Response) -> bool {
    let headers = answer.headers();
    let json = text_of(headers, &header::CONTENT_TYPE).starts_with("application/json");
    let whole = answer.body().size_hint().exact().is_some();
    answer.status() == StatusCode::OK && json && whole && !headers.contains_key(header::ETAG)
}

fn text_of<'a>(headers: &'a HeaderMap, name: &HeaderName) -> &'a str {
    let value = headers.get(name).and_then(|value| value.to_str().ok());
    value.unwrap_or_default()
}

/// Half of the digest is far more than is needed to tell two answers apart.
fn digest(body: &[u8]) -> String {
    let digest = Sha256::digest(body);
    let half = digest.first_chunk().copied().unwrap_or_default();
    format!("{:x}", u128::from_be_bytes(half))
}
