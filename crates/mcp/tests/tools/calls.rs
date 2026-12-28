// SPDX-License-Identifier: Apache-2.0
//! What an agent reads of each answer of the API (`answers.jsonl`), and how an input becomes a request.

use std::path::PathBuf;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{HeaderValue, Request, Response, StatusCode, header};
use ever_pinler_plugin_api::tool::RefusalStyle;
use serde_json::Value;

use crate::world::{Check, ask, recorded_tools, server};

/// Rows whose words this server does not give yet, each with the reason.
const NOT_YET: [(&str, &str); 1] = [(
    "a closed connection",
    "a call in the same process has no connection to close",
)];

fn rows() -> Vec<Value> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/tools/answers.jsonl");
    let text = std::fs::read_to_string(path).expect("the record");
    text.lines()
        .map(|line| serde_json::from_str(line).expect("a row"))
        .collect()
}

/// The answer the stand-in of the API gave.
fn api_answer(api: &Value) -> Response<Body> {
    let status = api["status"]
        .as_u64()
        .and_then(|status| u16::try_from(status).ok());
    let status = StatusCode::from_u16(status.unwrap_or(200)).expect("a status");
    let body = match &api["body"] {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    let mut answer = Response::new(Body::from(body));
    *answer.status_mut() = status;
    for (name, value) in api["headers"].as_object().into_iter().flatten() {
        let value = HeaderValue::from_str(value.as_str().expect("a header")).expect("a value");
        answer.headers_mut().insert(
            header::HeaderName::from_bytes(name.as_bytes()).expect("a name"),
            value,
        );
    }
    answer
}

#[tokio::test(flavor = "multi_thread")]
async fn every_answer_of_the_api_reads_as_it_did_for_an_agent() {
    let mut wrong = Vec::new();
    for row in rows() {
        let name = row["name"].as_str().expect("a name");
        let (tool, case) = name.split_once(": ").expect("a tool and a case");
        if NOT_YET.iter().any(|(skipped, _)| *skipped == case) {
            continue;
        }
        let mut tools = recorded_tools();
        for one in &mut tools {
            if one.note.name.as_str() == "list_public_tools" {
                one.note.refusal = RefusalStyle::Message;
            }
            if case == "never an answer" {
                one.note.wait_seconds = Some(1);
            }
        }
        let api = row["api"].clone();
        let never = api == "never";
        let answers = Arc::new(move |_: Request<Body>| {
            if never {
                // The runtime hands this thread's other tasks on first, so the wait of the tool still ends in time.
                tokio::task::block_in_place(|| {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                });
            }
            api_answer(&api)
        });
        let server = server(tools, Check::Usual, answers, &[]);
        let request = Request::post("/mcp")
            .header("accept", "application/json, text/event-stream")
            .header("content-type", "application/json")
            .header("authorization", "Bearer operator");
        let message = row["request"]["body"]
            .as_str()
            .expect("a message")
            .to_owned();
        let answer = ask(
            &server,
            request.body(Body::from(message)).expect("a request"),
        )
        .await;
        let body = to_bytes(answer.into_body(), usize::MAX)
            .await
            .expect("a body");
        let sent: Value = serde_json::from_slice(&body).expect("JSON");
        if sent != row["body"] {
            wrong.push(format!("{tool}: {case}: {sent}, recorded {}", row["body"]));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
