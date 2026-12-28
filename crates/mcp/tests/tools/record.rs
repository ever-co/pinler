// SPDX-License-Identifier: Apache-2.0
//! Every row of `door.jsonl` and `protocol.jsonl`, sent to the new tool server, gets the recorded answer.

use std::path::PathBuf;
use std::sync::Arc;

use axum::Json;
use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Request};
use axum::response::IntoResponse as _;
use serde_json::{Value, json};

use crate::world::{Check, ask, recorded_tools, server};

/// The origin the record trusts, beside another one.
const TRUSTED: [&str; 2] = ["https://other.example.com", "https://agent.example.com"];

/// Rows recorded with a list of trusted origins.
const WITH_TRUSTED_ORIGINS: [&str; 6] = [
    "a trusted origin",
    "a trusted origin in capitals",
    "a trusted origin with a port",
    "another origin",
    "the origin null",
    "a question before a request from a browser",
];

/// Rows this server does not answer yet, each with the reason.
const NOT_YET: [(&str, &str); 4] = [
    (
        "an unknown scope",
        "the remote check of a key, which comes with the remote dispatch",
    ),
    (
        "an unknown scope and a refused key",
        "the remote check of a key, which comes with the remote dispatch",
    ),
    (
        "no arguments where some are needed",
        "the check of an input against its schema",
    ),
    (
        "several wrong arguments",
        "the check of an input against its schema",
    ),
];

fn rows(file: &str) -> Vec<Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/tools")
        .join(file);
    let text = std::fs::read_to_string(path).expect("the record");
    text.lines()
        .map(|line| serde_json::from_str(line).expect("a row"))
        .collect()
}

/// What the check of the key answered in the record.
fn check_of(row: &Value) -> Check {
    match row["check"]["status"].as_u64() {
        None if row.get("check").is_none() => Check::Usual,
        Some(401) => Check::Refused,
        Some(403) => Check::Nothing,
        Some(429) => Check::Spent,
        _ => Check::Broken,
    }
}

/// The body the record shows in words.
fn body_of(row: &Value) -> Body {
    let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let mega = 2 * 1024 * 1024;
    let padded = |length: usize| format!("{ping}{}", " ".repeat(length - ping.len()));
    match row["name"].as_str() {
        Some("a body of 2 MB") => Body::from(padded(mega)),
        Some("a body over 2 MB") => Body::from(padded(mega + 1)),
        _ => row["request"]["body"]
            .as_str()
            .map_or_else(Body::empty, |body| Body::from(body.to_owned())),
    }
}

fn request_of(row: &Value) -> Request<Body> {
    let asked = &row["request"];
    let method = asked["method"].as_str().unwrap_or("POST");
    let path = asked["path"].as_str().unwrap_or("/mcp");
    let mut request = Request::builder().method(method).uri(path);
    let shown = asked.get("shown").is_some();
    let headers = if shown {
        usual_headers()
    } else {
        asked["headers"].clone()
    };
    for (name, value) in headers.as_object().into_iter().flatten() {
        request = request.header(name, value.as_str().expect("a header"));
    }
    request.body(body_of(row)).expect("a request")
}

fn usual_headers() -> Value {
    json!({
        "accept": "application/json, text/event-stream",
        "content-type": "application/json",
        "mcp-protocol-version": "2025-11-25",
        "authorization": "Bearer operator",
    })
}

/// What differs between the row and the answer, in words; empty when they agree.
fn differences(row: &Value, status: u16, headers: &HeaderMap, body: &[u8]) -> Vec<String> {
    let mut differences = Vec::new();
    let recorded = row["status"].as_u64().expect("a status");
    if u64::from(status) != recorded {
        differences.push(format!("status {status}, recorded {recorded}"));
    }
    for name in ["allow", "www-authenticate"] {
        let sent = headers.get(name).and_then(|value| value.to_str().ok());
        let kept = row["headers"][name].as_str();
        if sent != kept {
            differences.push(format!("{name} {sent:?}, recorded {kept:?}"));
        }
    }
    let kind = row["headers"]["content-type"].as_str().unwrap_or_default();
    if kind.starts_with("text/html") {
        return differences;
    }
    let sent = headers
        .get("content-type")
        .and_then(|value| value.to_str().ok());
    if !body.is_empty() && sent.map(media_type) != Some(media_type(kind)) {
        differences.push(format!("content-type {sent:?}, recorded {kind}"));
    }
    if let Some(different) = body_differs(&row["body"], body) {
        differences.push(different);
    }
    differences
}

/// The kind of a body without its parameters: JSON is always UTF-8, with or without `charset=utf-8`.
fn media_type(kind: &str) -> &str {
    kind.split(';').next().unwrap_or_default().trim()
}

fn body_differs(recorded: &Value, body: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(body);
    let recorded = match recorded {
        Value::String(words) => match serde_json::from_str::<Value>(words) {
            Ok(value) if !words.is_empty() => value,
            _ => return (text != *words).then(|| format!("body {text:?}, recorded {words:?}")),
        },
        other => other.clone(),
    };
    let Ok(mut sent) = serde_json::from_slice::<Value>(body) else {
        return Some(format!("body {text:?} is no JSON, recorded {recorded}"));
    };
    if let Some(Value::String(count)) = recorded.pointer("/result/tools") {
        let tools = sent
            .pointer("/result/tools")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        sent["result"]["tools"] = format!("{tools} tools").into();
        if *count != format!("{tools} tools") {
            return Some(format!("{tools} tools, recorded {count}"));
        }
    }
    (sent != recorded).then(|| format!("body {sent}, recorded {recorded}"))
}

async fn answered(file: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    let ok = Arc::new(|_| Json(json!({ "ok": true })).into_response());
    let tools = recorded_tools();
    for row in rows(file) {
        let name = row["name"].as_str().expect("a name").to_owned();
        if NOT_YET.iter().any(|(skipped, _)| *skipped == name) {
            continue;
        }
        let origins: &[&str] = if WITH_TRUSTED_ORIGINS.contains(&name.as_str()) {
            &TRUSTED
        } else {
            &[]
        };
        let server = server(tools.clone(), check_of(&row), ok.clone(), origins);
        let answer = ask(&server, request_of(&row)).await;
        let (status, headers) = (answer.status().as_u16(), answer.headers().clone());
        let body = to_bytes(answer.into_body(), usize::MAX)
            .await
            .expect("a body");
        for different in differences(&row, status, &headers, &body) {
            wrong.push(format!("{name}: {different}"));
        }
    }
    wrong
}

#[tokio::test]
async fn the_door_answers_every_recorded_request_as_the_old_server_did() {
    let wrong = answered("door.jsonl").await;
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[tokio::test]
async fn every_message_of_the_protocol_gets_the_recorded_answer() {
    let wrong = answered("protocol.jsonl").await;
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_row_left_out_names_why_and_exists() {
    let names: Vec<String> = ["door.jsonl", "protocol.jsonl"]
        .into_iter()
        .flat_map(rows)
        .filter_map(|row| row["name"].as_str().map(str::to_owned))
        .collect();
    for (skipped, why) in NOT_YET {
        assert!(
            names.iter().any(|name| name == skipped),
            "{skipped} is no row"
        );
        assert_ne!(why, "");
    }
}
