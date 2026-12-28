// SPDX-License-Identifier: Apache-2.0
//! How the input of an agent becomes a request of the API, and what no input can change.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::body::{Body, to_bytes};
use axum::http::request::Parts;
use axum::http::{Method, Request, Response, StatusCode};
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::name::{ModuleId, ToolName};
use ever_pinler_mcp::MOST_MESSAGES;
use ever_pinler_module_api::{AgentTool, ToolOperation};
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde_json::{Value, json};

use crate::world::{Check, ask, server};

/// One tool that reads a thing by its id, with a header of its own and two it may not write.
fn thing() -> AgentTool {
    let places = BTreeMap::from([
        ("thingId".to_owned(), Member::path("id")),
        ("trace".to_owned(), Member::header("x-trace")),
        ("credential".to_owned(), Member::header("authorization")),
        ("workspace".to_owned(), Member::header("x-pinler-workspace")),
    ]);
    AgentTool {
        note: ToolNote::new(ToolName::from_static("get_thing")),
        module: ModuleId::from_static("things"),
        description: "Read one thing.".to_owned(),
        hints: ToolHints::reads(),
        input: json!({ "type": "object" }),
        places,
        access: AccessRule::signed_in(),
        operation: Some(ToolOperation {
            id: "getThing".to_owned(),
            method: Method::GET,
            path: "/v1/things/{id}".to_owned(),
            takes_body: false,
        }),
    }
}

/// A server whose API keeps what it was sent and answers `{}`.
fn kept() -> (axum::Router, Arc<Mutex<Vec<Parts>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let keeps = seen.clone();
    let answers = Arc::new(move |request: Request<Body>| {
        let (parts, _) = request.into_parts();
        keeps.lock().expect("the list").push(parts);
        Response::new(Body::from("{}"))
    });
    (server(vec![thing()], Check::Usual, answers, &[]), seen)
}

fn request(body: &Value) -> Request<Body> {
    Request::post("/mcp")
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json")
        .header("authorization", "Bearer operator")
        .header("x-request-id", "agent-call-1")
        .body(Body::from(body.to_string()))
        .expect("a request")
}

/// The text of the answer to a call of `get_thing`, and whether it is an error.
async fn call(router: &axum::Router, input: Value) -> (String, bool) {
    let params = json!({ "name": "get_thing", "arguments": input });
    let asked = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params });
    let answer = ask(router, request(&asked)).await;
    let body = to_bytes(answer.into_body(), usize::MAX)
        .await
        .expect("a body");
    let body: Value = serde_json::from_slice(&body).expect("JSON");
    let result = &body["result"];
    let text = result["content"][0]["text"].as_str().expect("a text");
    (text.to_owned(), result["isError"] == true)
}

#[tokio::test]
async fn no_input_writes_the_credential_or_the_workspace() {
    let (router, seen) = kept();
    let input = json!({
        "thingId": "a b/c",
        "trace": "seen",
        "credential": "Bearer somebody-else",
        "workspace": "another",
    });
    let (text, failed) = call(&router, input).await;
    assert!(!failed, "{text}");
    let seen = seen.lock().expect("the list");
    let [sent] = seen.as_slice() else {
        panic!("one request, not {}", seen.len());
    };
    assert_eq!(sent.uri.path(), "/v1/things/a%20b%2Fc");
    let header = |name: &str| sent.headers.get(name).and_then(|value| value.to_str().ok());
    assert_eq!(header("authorization"), Some("Bearer operator"));
    assert_eq!(header("x-pinler-workspace"), None);
    assert_eq!(header("x-trace"), Some("seen"));
    assert_eq!(header("x-request-id"), Some("agent-call-1"));
}

#[tokio::test]
async fn a_list_stands_in_the_query_once_for_each_entry() {
    let mut tool = thing();
    tool.places.insert("tags".to_owned(), Member::query("tag"));
    tool.places
        .insert("limit".to_owned(), Member::query("limit"));
    let echo = Arc::new(|request: Request<Body>| {
        let query = request.uri().query().unwrap_or_default().to_owned();
        Response::new(Body::from(json!({ "query": query }).to_string()))
    });
    let router = server(vec![tool], Check::Usual, echo, &[]);
    let input = json!({ "thingId": "one", "tags": ["a,b", 4], "limit": 2 });
    let (text, failed) = call(&router, input).await;
    assert!(!failed, "{text}");
    let received: Value = serde_json::from_str(&text).expect("the query");
    assert_eq!(received["query"], "limit=2&tag=a%2Cb&tag=4");
    let (text, _) = call(&router, json!({ "thingId": "one", "tags": [] })).await;
    let received: Value = serde_json::from_str(&text).expect("the query");
    assert_eq!(received["query"], "");
}

#[tokio::test]
async fn the_texts_a_note_names_are_trimmed_wherever_they_are() {
    let mut tool = thing();
    let trimmed = [
        "name",
        "words[]",
        "checks[].name",
        "owner.name",
        "missing[].name",
    ];
    tool.note = tool.note.trim(&trimmed);
    let inputs = ["name", "words", "checks", "owner", "note"];
    tool.places = inputs
        .map(|input| (input.to_owned(), Member::body(input)))
        .into();
    tool.operation = Some(ToolOperation {
        id: "addThing".to_owned(),
        method: Method::POST,
        path: "/v1/things".to_owned(),
        takes_body: true,
    });
    let echo = Arc::new(|request: Request<Body>| Response::new(request.into_body()));
    let router = server(vec![tool], Check::Usual, echo, &[]);
    let sent = json!({
        "name": " a b ", "words": [" c ", 4, "d"], "checks": [{ "name": " e ", "id": " f " }, " g "],
        "owner": { "name": " h " }, "note": " i ",
    });
    let (text, failed) = call(&router, sent).await;
    assert!(!failed, "{text}");
    let received: Value = serde_json::from_str(&text).expect("the body");
    let expected = json!({
        "name": "a b", "words": ["c", 4, "d"], "checks": [{ "name": "e", "id": " f " }, " g "],
        "owner": { "name": "h" }, "note": " i ",
    });
    assert_eq!(received, expected);
    let (text, failed) = call(&router, json!({ "words": " c ", "checks": "d" })).await;
    assert!(!failed, "{text}");
    let received: Value = serde_json::from_str(&text).expect("the body");
    assert_eq!(received, json!({ "words": " c ", "checks": "d" }));
}

#[tokio::test]
async fn a_path_value_that_is_missing_or_climbs_fails_the_tool() {
    let (router, seen) = kept();
    for climbing in [".", "..", ""] {
        let (text, failed) = call(&router, json!({ "thingId": climbing })).await;
        assert!(failed, "{climbing}: {text}");
        assert!(text.ends_with("thingId cannot stand in a path"), "{text}");
    }
    let (text, failed) = call(&router, json!({})).await;
    assert!(failed && text.ends_with("thingId is required"), "{text}");
    assert_eq!(seen.lock().expect("the list").len(), 0);
}

#[tokio::test]
async fn one_body_holds_a_limited_number_of_messages() {
    let (router, _) = kept();
    let ping = |id: usize| json!({ "jsonrpc": "2.0", "id": id, "method": "ping" });
    let most: Vec<Value> = (0..MOST_MESSAGES).map(ping).collect();
    let answer = ask(&router, request(&Value::Array(most))).await;
    assert_eq!(answer.status(), StatusCode::OK);

    let too_many: Vec<Value> = (0..=MOST_MESSAGES).map(ping).collect();
    let answer = ask(&router, request(&Value::Array(too_many))).await;
    assert_eq!(answer.status(), StatusCode::BAD_REQUEST);
    let body = to_bytes(answer.into_body(), usize::MAX)
        .await
        .expect("a body");
    let body: Value = serde_json::from_slice(&body).expect("JSON");
    assert_eq!(body["error"]["code"], -32600);
}

#[tokio::test]
async fn a_repeated_id_is_answered_once() {
    let (router, _) = kept();
    let ping = json!({ "jsonrpc": "2.0", "id": 7, "method": "ping" });
    let answer = ask(&router, request(&json!([ping, ping, ping]))).await;
    let body = to_bytes(answer.into_body(), usize::MAX)
        .await
        .expect("a body");
    let body: Value = serde_json::from_slice(&body).expect("JSON");
    assert_eq!(body, json!({ "jsonrpc": "2.0", "id": 7, "result": {} }));
}
