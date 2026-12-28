// SPDX-License-Identifier: Apache-2.0
//! Writes that happen once, however often they are sent.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::body::{Body, Bytes};
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use ever_pinler_core::problem::Problem;
use ever_pinler_db::TenantTxn;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use time::OffsetDateTime;

use crate::answer::{ApiError, ApiResult};
use crate::body::read_whole;
use crate::policy::RequestKey;
use crate::request_keys::{self, Kept};

const HEADER: HeaderName = HeaderName::from_static("idempotency-key");
/// Set on an answer that was given before.
const REPLAYED: HeaderName = HeaderName::from_static("idempotency-replayed");

/// The request key a caller sent, for an operation that keeps it on its own record
/// ([`RequestKey::RecordAnswers`]). Absent when the operation declares none or the caller sent none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentKey(pub Option<String>);

impl<S: Sync> FromRequestParts<S> for SentKey {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> ApiResult<Self> {
        let call = parts.extensions.get::<Arc<KeyedCall>>();
        Ok(Self(call.map(|call| call.key.clone())))
    }
}

/// Makes a write of an operation with [`RequestKey::StoredAnswer`] happen once. The key is claimed inside the
/// transaction of the write, so a server that dies leaves neither an answer without its effect nor an effect without its
/// answer. A second request with the key waits for the first and gets the same answer.
///
/// ```
/// # use axum::http::StatusCode;
/// # use axum::response::Response;
/// # use ever_pinler_db::TenantTxn;
/// # use ever_pinler_http::{ApiResult, Once};
/// # use time::OffsetDateTime;
/// async fn add_note(once: Once, txn: TenantTxn, now: OffsetDateTime) -> ApiResult<Response> {
///     if let Some(answer) = once.earlier(&txn, now).await? {
///         return Ok(answer);
///     }
///     // ... write with `txn` ...
///     let note = serde_json::json!({ "id": 1 });
///     once.keep(txn, StatusCode::CREATED, &note).await
/// }
/// ```
#[derive(Debug, Clone)]
pub struct Once(Option<Arc<KeyedCall>>);

/// A request with a key: what it asks for, as a digest.
#[derive(Debug)]
pub(crate) struct KeyedCall {
    pub(crate) key: String,
    pub(crate) operation: String,
    pub(crate) digest: Vec<u8>,
    claimed: AtomicBool,
}

impl<S: Sync> FromRequestParts<S> for Once {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> ApiResult<Self> {
        Ok(Self(parts.extensions.get::<Arc<KeyedCall>>().cloned()))
    }
}

impl Once {
    /// Claims the key in this transaction, before anything is written. The answer, when the same request came before.
    /// The same key with another request is refused.
    pub async fn earlier(
        &self,
        txn: &TenantTxn,
        now: OffsetDateTime,
    ) -> ApiResult<Option<Response>> {
        let Some(call) = &self.0 else {
            return Ok(None);
        };
        call.claimed.store(true, Ordering::Relaxed);
        if request_keys::claim(txn, call, now).await? {
            return Ok(None);
        }
        let kept = request_keys::find(txn, call).await?;
        let kept = kept.ok_or_else(|| ApiError::internal("a claimed request key is gone"))?;
        if kept.digest != call.digest {
            let message = "This idempotency key belongs to another request.";
            return Err(Problem::conflict("request_key_taken", message).into());
        }
        replay(kept).map(Some)
    }

    /// Keeps the answer beside what was written, commits both, and answers.
    pub async fn keep<T>(
        &self,
        txn: TenantTxn,
        status: StatusCode,
        answer: &T,
    ) -> ApiResult<Response>
    where
        T: Serialize + Sync,
    {
        self.keep_without(txn, status, answer, &[]).await
    }

    /// Like [`keep`](Self::keep), for an answer with secrets that are shown one time. These members are left out of what
    /// is kept, so a repeated request does not get them.
    pub async fn keep_without<T>(
        &self,
        txn: TenantTxn,
        status: StatusCode,
        answer: &T,
        secrets: &[&str],
    ) -> ApiResult<Response>
    where
        T: Serialize + Sync,
    {
        let answer = serde_json::to_value(answer).map_err(ApiError::internal)?;
        if let Some(call) = &self.0 {
            let mut kept = answer.clone();
            if let Value::Object(members) = &mut kept {
                members.retain(|name, _| !secrets.contains(&name.as_str()));
            }
            request_keys::keep(&txn, call, status.as_u16(), kept.to_string()).await?;
        }
        txn.commit().await?;
        Ok((status, axum::Json(answer)).into_response())
    }
}

fn replay(kept: Kept) -> ApiResult<Response> {
    let Some((status, answer)) = kept.answer else {
        let message = "This request was handled before, and its answer was not kept.";
        return Err(Problem::conflict("request_key_without_answer", message).into());
    };
    let status = StatusCode::from_u16(status).map_err(ApiError::internal)?;
    let headers = [
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        ),
        (REPLAYED, HeaderValue::from_static("true")),
    ];
    Ok((status, headers, answer).into_response())
}

/// Reads the request key of an operation that declares one and leaves it on the request. The body comes back, because the
/// digest of a stored answer needs all of it.
pub async fn read_request_key(
    rule: RequestKey,
    operation: &str,
    parts: &mut Parts,
    body: Body,
) -> ApiResult<Body> {
    let (required, keeps_answer) = match rule {
        RequestKey::None => return Ok(body),
        RequestKey::StoredAnswer { required } => (required, true),
        RequestKey::RecordAnswers { required } => (required, false),
    };
    let sent = parts.headers.get(&HEADER);
    let Some(key) = sent.map(HeaderValue::as_bytes) else {
        return if required { Err(no_key()) } else { Ok(body) };
    };
    let key = String::from_utf8(key.to_vec()).ok();
    let key = key.filter(|key| is_key(key)).ok_or_else(no_key)?;
    let mut call = KeyedCall {
        key,
        operation: operation.to_owned(),
        digest: Vec::new(),
        claimed: AtomicBool::new(!keeps_answer),
    };
    if !keeps_answer {
        parts.extensions.insert(Arc::new(call));
        return Ok(body);
    }
    let body = read_whole(body).await?;
    call.digest = digest(parts, &body);
    parts.extensions.insert(Arc::new(call));
    Ok(Body::from(body))
}

/// The complaint about a handler that declares a stored answer and keeps none, after it wrote something.
#[must_use]
pub fn unclaimed_request_key(call: Option<&KeyedRequest>) -> Option<String> {
    let call = &call?.0;
    if call.claimed.load(Ordering::Relaxed) {
        return None;
    }
    let operation = &call.operation;
    Some(format!(
        "{operation} declares a stored answer and does not use `Once`"
    ))
}

/// A request that came with a key, for whoever looks at the answer.
#[derive(Debug, Clone)]
pub struct KeyedRequest(Arc<KeyedCall>);

impl KeyedRequest {
    /// The one of a request whose key was read.
    #[must_use]
    pub fn of(parts: &Parts) -> Option<Self> {
        parts.extensions.get::<Arc<KeyedCall>>().cloned().map(Self)
    }
}

fn no_key() -> ApiError {
    Problem::bad_request("Invalid Idempotency-Key.").into()
}

fn is_key(key: &str) -> bool {
    let sound = |byte: u8| byte.is_ascii_alphanumeric() || b"_:.-".contains(&byte);
    (1..=160).contains(&key.len()) && key.bytes().all(sound)
}

/// What a request asks for: its address and its body. The order of the members and the spaces between them do not count.
fn digest(parts: &Parts, body: &Bytes) -> Vec<u8> {
    let address = parts
        .uri
        .path_and_query()
        .map_or("/", |address| address.as_str());
    let mut digest = Sha256::new();
    digest.update(address.as_bytes());
    digest.update([0]);
    match serde_json::from_slice::<Value>(body) {
        Ok(value) => digest.update(value.to_string().as_bytes()),
        Err(_) => digest.update(body),
    }
    digest.finalize().to_vec()
}
