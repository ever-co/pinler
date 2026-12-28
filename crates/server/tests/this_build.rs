// SPDX-License-Identifier: Apache-2.0
//! The modules as `compose` puts them together, in a server, with the example module beside them.
#![expect(
    clippy::expect_used,
    unreachable_pub,
    dead_code,
    reason = "a test stops where it fails, and the example module does more than this test asks for"
)]

mod common;
#[path = "../../module-api/tests/example_module/store.rs"]
mod store;
#[path = "../../module-api/tests/example_module/words.rs"]
mod words;

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Body;
use axum::http::request::Parts;
use axum::http::{Request, StatusCode};
use ever_pinler_api::compose;
use ever_pinler_auth::CredentialProvider;
use ever_pinler_auth::native::WORKSPACE_HEADER;
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::async_trait;
use ever_pinler_core::env::Env;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_plugin_host::migration_set;
use ever_pinler_server::{Role, Running, ServerParts, product, start};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};

use crate::common::{OPERATOR_KEYS, config, send};
use crate::words::WordsModule;

/// The name of a workspace is the key of its operator. The header of the chosen workspace, when it comes, chooses
/// another one, as it does for a person who belongs to both.
struct Names;

#[async_trait]
impl CredentialProvider for Names {
    async fn resolve(
        &self,
        parts: &Parts,
        _: &CredentialNeed,
    ) -> Result<Option<Principal>, Problem> {
        let sent = parts
            .headers
            .get("authorization")
            .and_then(|value| value.to_str().ok());
        let key = sent.map(|sent| sent.strip_prefix("Bearer ").unwrap_or(sent));
        let chosen = parts.headers.get(WORKSPACE_HEADER);
        let chosen = chosen.and_then(|value| value.to_str().ok());
        let workspaces = two_workspaces();
        let mut found = workspaces
            .iter()
            .filter(|one| key == Some(one.name.as_str()));
        let Some(workspace) = found.next() else {
            return Ok(None);
        };
        let other = workspaces
            .iter()
            .find(|one| chosen == Some(one.id.to_string().as_str()));
        Ok(Some(operator_of(other.unwrap_or(workspace))))
    }
}

/// A server with these modules.
async fn server(database: &TestDatabase, modules: &str) -> Running {
    let addresses = database.addresses();
    let variables = [
        ("DATABASE_URL", addresses.owner.as_str()),
        ("PINLER_RUNTIME_DATABASE_URL", addresses.runtime.as_str()),
        ("PINLER_MODULES", modules),
        OPERATOR_KEYS,
    ];
    let pairs = variables.map(|(name, value)| (name.to_owned(), value.to_owned()));
    let env: Env<HashMap<String, String>> = Env::from_source(pairs.into());
    let build = compose().module(WordsModule);
    let settings = config(&variables);
    let parts = product(&settings, &env, &build).await;
    let parts = ServerParts {
        credentials: Arc::new(Names),
        ..parts.expect("a sound build")
    };
    start(&settings, parts).await.expect("a server")
}

async fn ask(server: &Running, key: &str, request: &str, body: &str) -> (StatusCode, Value) {
    let (method, path) = request.split_once(' ').expect("a method and a path");
    let request = Request::builder().method(method).uri(path);
    let request = request.header("authorization", key);
    let request = request.header("content-type", "application/json");
    let request = request.body(Body::from(body.to_owned()));
    let api = server.address(Role::Api).expect("an address");
    let answer = send(api, request.expect("a request")).await;
    let body = serde_json::from_str(&answer.text);
    (answer.status, body.expect("an answer in JSON"))
}

#[tokio::test]
async fn a_module_is_switched_off_and_on_over_the_network() {
    let database = TestDatabase::migrated([migration_set()]).await;
    let server = server(&database, "platform,words").await;
    let switch = "PATCH /v1/platform/modules/words";
    let words = async |key| ask(&server, key, "GET /v1/words", "").await;
    assert_eq!(words("acme").await.0, StatusCode::OK);

    let (status, off) = ask(&server, "acme", switch, r#"{"on":false}"#).await;
    assert_eq!(status, StatusCode::OK, "{off}");
    assert_eq!(off["on"], false);
    let (status, problem) = words("acme").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(problem["code"], "module_off");
    assert_eq!(words("birch").await.0, StatusCode::OK);

    let (_, on) = ask(&server, "acme", switch, r#"{"on":true}"#).await;
    assert_eq!(on["on"], true);
    assert_eq!(words("acme").await.0, StatusCode::OK);

    let itself = "PATCH /v1/platform/modules/platform";
    let (status, problem) = ask(&server, "acme", itself, r#"{"on":false}"#).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(problem["code"], "always_on");
    assert!(server.stop().await);
}

/// What was switched is kept by the host, so it holds where nobody can look at it.
#[tokio::test]
async fn a_module_stays_off_in_an_installation_without_the_page() {
    let database = TestDatabase::migrated([migration_set()]).await;
    let first = server(&database, "platform,words").await;
    let switch = "PATCH /v1/platform/modules/words";
    let (status, _) = ask(&first, "acme", switch, r#"{"on":false}"#).await;
    assert_eq!(status, StatusCode::OK);
    assert!(first.stop().await);

    let second = server(&database, "words").await;
    let (status, problem) = ask(&second, "acme", "GET /v1/words", "").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(problem["code"], "module_off");
    let list = "GET /v1/platform/modules";
    let (status, _) = ask(&second, "acme", list, "").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(second.stop().await);
}

/// One message to the tool server, with the key of a workspace.
async fn message(server: &Running, key: Option<&str>, message: &Value) -> (StatusCode, Value) {
    let request = Request::post("/mcp");
    sent(server, request, key, message).await
}

/// One message to the tool server in a request that already holds some headers.
async fn sent(
    server: &Running,
    request: axum::http::request::Builder,
    key: Option<&str>,
    message: &Value,
) -> (StatusCode, Value) {
    let request = request
        .header("accept", "application/json, text/event-stream")
        .header("content-type", "application/json");
    let request = match key {
        Some(key) => request.header("authorization", format!("Bearer {key}")),
        None => request,
    };
    let request = request.body(Body::from(message.to_string()));
    let tools = server
        .address(Role::Mcp)
        .expect("the address of the tool server");
    let answer = send(tools, request.expect("a request")).await;
    (
        answer.status,
        serde_json::from_str(&answer.text).unwrap_or_default(),
    )
}

/// The names of the tools the key of a workspace sees.
async fn tool_names(server: &Running, key: &str) -> Vec<String> {
    let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    let (_, listed) = message(server, Some(key), &list).await;
    let tools = listed["result"]["tools"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let names = tools.iter().filter_map(|tool| tool["name"].as_str());
    names.map(str::to_owned).collect()
}

/// Calls a tool, and gives back the text it answered and whether it is an error.
async fn call(server: &Running, key: &str, tool: &str, input: Value) -> (String, bool) {
    let params = json!({ "name": tool, "arguments": input });
    let asked = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params });
    let (status, answered) = message(server, Some(key), &asked).await;
    assert_eq!(status, StatusCode::OK, "{answered}");
    let result = &answered["result"];
    let text = result["content"][0]["text"]
        .as_str()
        .expect("a text")
        .to_owned();
    (text, result["isError"] == true)
}

#[tokio::test]
async fn an_agent_works_through_the_guard_of_the_api() {
    let database = TestDatabase::migrated([migration_set()]).await;
    let server = server(&database, "platform,words").await;
    let names = tool_names(&server, "acme").await;
    for name in ["who_am_i", "switch_module", "list_words", "add_word"] {
        assert!(
            names.iter().any(|one| one == name),
            "{name} is missing from {names:?}"
        );
    }
    let (me, _) = call(&server, "acme", "who_am_i", json!({})).await;
    let me: Value = serde_json::from_str(&me).expect("JSON");
    assert_eq!(
        (&me["caller"], &me["workspace"]["name"]),
        (&json!("operator_key"), &json!("acme"))
    );
    let (added, failed) = call(&server, "acme", "add_word", json!({ "text": "agent" })).await;
    assert!(!failed && added.contains("\"agent\""), "{added}");
    let (listed, _) = call(&server, "acme", "list_words", json!({})).await;
    assert!(listed.contains("\"agent\""), "{listed}");
    let (elsewhere, _) = call(&server, "birch", "list_words", json!({})).await;
    assert!(!elsewhere.contains("\"agent\""), "{elsewhere}");

    let off = json!({ "moduleId": "words", "on": false });
    let (switched, failed) = call(&server, "acme", "switch_module", off).await;
    assert!(!failed, "{switched}");
    assert!(
        !tool_names(&server, "acme")
            .await
            .contains(&"list_words".to_owned())
    );
    let (refused, failed) = call(&server, "acme", "list_words", json!({})).await;
    assert!(failed);
    assert!(
        refused.contains("This module is switched off here."),
        "{refused}"
    );
    assert!(
        tool_names(&server, "birch")
            .await
            .contains(&"list_words".to_owned())
    );

    let ping = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });
    assert_eq!(
        message(&server, None, &ping).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        message(&server, Some("nobody"), &ping).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert!(server.stop().await);
}

/// The text of a tool that answered without an error.
async fn answered(server: &Running, key: &str, tool: &str, input: Value) -> Value {
    let (text, failed) = call(server, key, tool, input).await;
    assert!(!failed, "{tool}: {text}");
    serde_json::from_str(&text).expect("JSON")
}

#[tokio::test]
async fn an_agent_reaches_nothing_of_another_workspace_or_site() {
    let database = TestDatabase::migrated([migration_set()]).await;
    let server = server(&database, "platform,words").await;
    let ping = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });
    let elsewhere = Request::post("/mcp").header("origin", "https://elsewhere.example.com");
    let (status, _) = sent(&server, elsewhere, Some("acme"), &ping).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let word = answered(&server, "acme", "add_word", json!({ "text": "kept" })).await;
    let id = word["id"].as_str().expect("an id").to_owned();
    let mine = answered(&server, "acme", "get_word", json!({ "id": id })).await;
    assert_eq!(mine["text"], "kept");
    let (theirs, failed) = call(&server, "birch", "get_word", json!({ "id": id })).await;
    assert!(failed && theirs.contains("Word not found."), "{theirs}");

    let [_, birch] = two_workspaces();
    let me = json!({ "name": "who_am_i", "arguments": {} });
    let asked = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": me });
    let chosen = Request::post("/mcp").header(WORKSPACE_HEADER, birch.id.to_string());
    let (_, answer) = sent(&server, chosen, Some("acme"), &asked).await;
    let text = answer["result"]["content"][0]["text"]
        .as_str()
        .expect("a text");
    let me: Value = serde_json::from_str(text).expect("JSON");
    assert_eq!(me["workspace"]["name"], "acme", "{me}");
    assert!(server.stop().await);
}
