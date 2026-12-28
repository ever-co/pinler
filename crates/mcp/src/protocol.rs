// SPDX-License-Identifier: Apache-2.0
//! The messages of the protocol: a handshake, a ping, the list of tools and calls. Nothing is kept between requests.

use std::collections::HashSet;

use axum::Json;
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use ever_pinler_core::PLATFORM_VERSION;
use ever_pinler_core::principal::Principal;
use ever_pinler_module_api::AgentTool;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::ToolServer;
use crate::answer::{Reply, refused};

/// The revisions of the protocol this server answers, the newest first.
pub const REVISIONS: [&str; 5] = [
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
    "2024-10-07",
];

/// The revision a handshake gets when it names one this server does not know.
pub const LATEST: &str = REVISIONS[0];

const REVISION_HEADER: &str = "mcp-protocol-version";
/// The most messages one body may hold.
pub const MOST_MESSAGES: usize = 100;
const NOT_A_MESSAGE: &str = "Parse error: Invalid JSON-RPC message";

/// A request: it gets an answer.
#[derive(Debug)]
struct Asked {
    id: Value,
    method: String,
    params: Option<Value>,
}

/// The requests of one body, in their order. Notifications and answers of the client need nothing back.
#[derive(Debug)]
pub(crate) struct Messages(Vec<Asked>);

impl Messages {
    /// Reads one message or a list of them. One that breaks the envelope refuses the whole body.
    pub(crate) fn read(body: Value, headers: &HeaderMap) -> Result<Self, Response> {
        let messages = match body {
            Value::Array(messages) => messages,
            one => vec![one],
        };
        if messages.len() > MOST_MESSAGES {
            let words = format!("Invalid Request: One body holds at most {MOST_MESSAGES} messages");
            return Err(refused(StatusCode::BAD_REQUEST, -32600, &words));
        }
        let mut asked = Vec::new();
        for message in &messages {
            if let Some(one) = request(message)? {
                asked.push(one);
            }
        }
        let opens = asked.iter().any(|one| one.method == "initialize");
        if opens && messages.len() > 1 {
            let words = "Invalid Request: Only one initialization request is allowed";
            return Err(refused(StatusCode::BAD_REQUEST, -32600, words));
        }
        if !opens {
            known_revision(headers)?;
        }
        Ok(Self(asked))
    }

    pub(crate) async fn answer(
        self,
        server: &ToolServer,
        caller: &Principal,
        sent: &Parts,
        tools: &[&AgentTool],
    ) -> Response {
        let mut replies: Vec<Reply> = Vec::new();
        let mut answered = HashSet::new();
        for asked in self.0 {
            if !answered.insert(asked.id.to_string()) {
                continue;
            }
            replies.push(server.one(asked, caller, sent, tools).await);
        }
        match replies.len() {
            0 => StatusCode::ACCEPTED.into_response(),
            1 => Json(replies.remove(0)).into_response(),
            _ => Json(replies).into_response(),
        }
    }
}

/// A request, or nothing for a notification or an answer of the client.
fn request(message: &Value) -> Result<Option<Asked>, Response> {
    let not_a_message = || refused(StatusCode::BAD_REQUEST, -32700, NOT_A_MESSAGE);
    let Some(members) = message.as_object() else {
        return Err(not_a_message());
    };
    if members.get("jsonrpc") != Some(&json!("2.0")) {
        return Err(not_a_message());
    }
    let id = members.get("id");
    let fits = id.is_none_or(|id| id.is_string() || id.is_number());
    if !fits {
        return Err(not_a_message());
    }
    let method = members.get("method").and_then(Value::as_str);
    let is_answer = members.contains_key("result") || members.contains_key("error");
    match (method, id) {
        (Some(method), Some(id)) => Ok(Some(Asked {
            id: id.clone(),
            method: method.to_owned(),
            params: members.get("params").cloned(),
        })),
        (Some(_), None) => Ok(None),
        (None, Some(_)) if is_answer => Ok(None),
        _ => Err(not_a_message()),
    }
}

fn known_revision(headers: &HeaderMap) -> Result<(), Response> {
    let Some(named) = headers.get(REVISION_HEADER) else {
        return Ok(());
    };
    let named = String::from_utf8_lossy(named.as_bytes());
    if REVISIONS.contains(&named.as_ref()) {
        return Ok(());
    }
    let known = REVISIONS.join(", ");
    let words =
        format!("Bad Request: Unsupported protocol version: {named} (supported versions: {known})");
    Err(refused(StatusCode::BAD_REQUEST, -32000, &words))
}

/// A wrong shape of the parameters, in the words of the old library.
#[derive(Debug, Serialize)]
struct Issue {
    expected: &'static str,
    code: &'static str,
    path: Vec<&'static str>,
    message: String,
}

fn issue(expected: &'static str, path: &[&'static str], found: Option<&Value>) -> Issue {
    let received = match found {
        None => "undefined",
        Some(Value::Null) => "null",
        Some(Value::Array(_)) => "array",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Object(_)) => "object",
    };
    Issue {
        expected,
        code: "invalid_type",
        path: path.to_vec(),
        message: format!("Invalid input: expected {expected}, received {received}"),
    }
}

fn issues(id: Value, issues: &[Issue]) -> Reply {
    let words = serde_json::to_string_pretty(issues).unwrap_or_default();
    Reply::failed(id, -32603, words)
}

/// The parameters of a request as an object, or an empty one.
fn members(params: Option<&Value>) -> Map<String, Value> {
    params
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

impl ToolServer {
    async fn one(
        &self,
        asked: Asked,
        caller: &Principal,
        sent: &Parts,
        tools: &[&AgentTool],
    ) -> Reply {
        let Asked { id, method, params } = asked;
        match method.as_str() {
            "initialize" => handshake(id, params.as_ref()),
            "ping" => Reply::done(id, json!({})),
            "tools/list" => list(id, tools),
            "tools/call" => self.called(id, params.as_ref(), (caller, sent)).await,
            _ => Reply::failed(id, -32601, "Method not found"),
        }
    }

    async fn called(
        &self,
        id: Value,
        params: Option<&Value>,
        (caller, sent): (&Principal, &Parts),
    ) -> Reply {
        let Some(params) = params.and_then(Value::as_object) else {
            return issues(id, &[issue("object", &["params"], params)]);
        };
        let name = params.get("name");
        let mut wrong = Vec::new();
        if !name.is_some_and(Value::is_string) {
            wrong.push(issue("string", &["params", "name"], name));
        }
        let arguments = params.get("arguments");
        if arguments.is_some_and(|arguments| !arguments.is_object()) {
            wrong.push(issue("record", &["params", "arguments"], arguments));
        }
        if !wrong.is_empty() {
            return issues(id, &wrong);
        }
        if params.contains_key("task") {
            let words = "Server does not support task creation (required for tools/call)";
            return Reply::failed(id, -32603, words);
        }
        let name = name.and_then(Value::as_str).unwrap_or_default();
        let arguments = members(arguments);
        let result = self.call(name, arguments, (caller, sent)).await;
        Reply::done(id, result)
    }
}

fn handshake(id: Value, params: Option<&Value>) -> Reply {
    let params = members(params);
    let wanted = params.get("protocolVersion");
    let mut wrong = Vec::new();
    if !wanted.is_some_and(Value::is_string) {
        wrong.push(issue("string", &["params", "protocolVersion"], wanted));
    }
    for member in ["capabilities", "clientInfo"] {
        let found = params.get(member);
        if !found.is_some_and(Value::is_object) {
            wrong.push(issue("object", &["params", member], found));
        }
    }
    if !wrong.is_empty() {
        return issues(id, &wrong);
    }
    let wanted = wanted.and_then(Value::as_str).unwrap_or(LATEST);
    let revision = REVISIONS
        .iter()
        .find(|one| **one == wanted)
        .unwrap_or(&LATEST);
    let result = json!({
        "protocolVersion": revision,
        "capabilities": { "tools": { "listChanged": true } },
        "serverInfo": { "name": "ever-pinler", "version": PLATFORM_VERSION },
    });
    Reply::done(id, result)
}

fn list(id: Value, tools: &[&AgentTool]) -> Reply {
    let shown: Vec<Value> = tools
        .iter()
        .map(|tool| crate::registry::shown(tool))
        .collect();
    Reply::done(id, json!({ "tools": shown }))
}
