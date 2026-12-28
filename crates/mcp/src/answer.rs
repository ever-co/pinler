// SPDX-License-Identifier: Apache-2.0
//! The envelopes of the protocol, with their members in the order the old server wrote them.

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde_json::Value;

/// The answer to one request.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub(crate) enum Reply {
    /// It worked.
    Done {
        result: Value,
        jsonrpc: &'static str,
        id: Value,
    },
    /// It did not.
    Failed {
        jsonrpc: &'static str,
        id: Value,
        error: Fault,
    },
}

/// A code and its words.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Fault {
    code: i32,
    message: String,
}

impl Reply {
    pub(crate) const fn done(id: Value, result: Value) -> Self {
        Self::Done {
            result,
            jsonrpc: "2.0",
            id,
        }
    }

    pub(crate) fn failed(id: Value, code: i32, message: impl Into<String>) -> Self {
        Self::Failed {
            jsonrpc: "2.0",
            id,
            error: Fault {
                code,
                message: message.into(),
            },
        }
    }
}

/// A refusal of the whole message, before any request in it is answered.
#[derive(Debug, Serialize)]
struct Refused {
    jsonrpc: &'static str,
    error: Fault,
    id: Value,
}

/// The message as a whole is refused, with an HTTP status.
pub(crate) fn refused(status: StatusCode, code: i32, message: &str) -> Response {
    let body = Refused {
        jsonrpc: "2.0",
        error: Fault {
            code,
            message: message.to_owned(),
        },
        id: Value::Null,
    };
    (status, Json(body)).into_response()
}

/// A plain answer of the door, such as `Unauthorized`.
pub(crate) fn plain(status: StatusCode) -> Response {
    let words = status.canonical_reason().unwrap_or_default();
    let mut answer = (status, words).into_response();
    let text = HeaderValue::from_static("text/plain; charset=utf-8");
    answer.headers_mut().insert(header::CONTENT_TYPE, text);
    answer
}

/// The result of a call that worked: one text.
pub(crate) fn success(text: &str) -> Value {
    serde_json::json!({ "content": [{ "type": "text", "text": text }] })
}

/// The result of a call that did not: one text an agent reads.
pub(crate) fn failure(text: &str) -> Value {
    serde_json::json!({ "content": [{ "type": "text", "text": text }], "isError": true })
}
