// SPDX-License-Identifier: Apache-2.0
//! A tool of a workspace on a made-up tool server: the greeting, the call and what each answer of the server means.
#![allow(clippy::unwrap_used, reason = "a test stops at a file it cannot read")]

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_catalog_api::{Catalog, Place, Rates, read_files};
use ever_pinler_core::contract::Failure;
use ever_pinler_plugin_api::plugin::{Plugin, registration_problems};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_tools_mcp::{McpRunner, ToolsMcp};
use ever_pinler_test_utils::{call_in, two_workspaces};
use ever_pinler_tool_runner_api::{
    BROKEN_ANSWER, INPUT_REFUSED, KEY_REFUSED, Keys, NOT_REACHED, Outcome, PROVIDER_FAILED,
    REFUSED, RunAnswer, RunRequest, TOO_MANY_REQUESTS, ToolRunner,
};
use serde_json::{Map, Value, json};

const PROVIDER: &str = "kind: provider
version: 1
id: zeta
title: Zeta
about: The tool server of one workspace, made up for tests.
home: https://zeta.test
docs: https://zeta.test/docs
areas: [web]
origin: https://tools.zeta.test/mcp
access: { way: none }
terms: { resale: ownKeyOnly, source: https://zeta.test/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

const TOOL: &str = "kind: tool
version: 1
id: zeta.lookup
title: Look up a company
about: Asks the tool server of the workspace about a company.
effect: read
runs: mcp
input: { type: object, required: [domain], properties: { domain: { type: string } } }
request: { call: company_lookup }
answer: { form: json, empty: \"name == null\" }
price: { per: free, source: https://zeta.test/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

const EXCHANGES: &str = r#"{
  "about": "A made-up tool server that greets, keeps a session and answers about a few domains.",
  "exchanges": [
    { "name": "greeting",
      "request": { "method": "POST", "url": "https://tools.zeta.test/mcp", "body": { "method": "initialize" },
        "headers": { "accept": "application/json, text/event-stream" } },
      "answer": { "headers": { "Mcp-Session-Id": "s-1" }, "json": { "jsonrpc": "2.0", "id": 1,
        "result": { "protocolVersion": "2025-03-26", "capabilities": { "tools": {} }, "serverInfo": { "name": "zeta", "version": "1" } } } } },
    { "name": "ready",
      "request": { "method": "POST", "url": "https://tools.zeta.test/mcp", "body": { "method": "notifications/initialized" },
        "headers": { "mcp-session-id": "s-1" } },
      "answer": { "status": 202, "text": "" } },
    { "name": "roe",
      "request": { "method": "POST", "url": "https://tools.zeta.test/mcp",
        "headers": { "mcp-session-id": "s-1", "mcp-protocol-version": "2025-03-26" },
        "body": { "method": "tools/call", "params": { "name": "company_lookup", "arguments": { "domain": "roe.test" } } } },
      "answer": { "headers": { "content-type": "text/event-stream" },
        "text": "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\",\"params\":{}}\n\nevent: message\ndata: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"content\":[{\"type\":\"text\",\"text\":\"{\\\"name\\\":\\\"Roe Bakery\\\",\\\"employees\\\":12}\"}]}}\n\n" } },
    { "name": "gone",
      "request": { "method": "POST", "url": "https://tools.zeta.test/mcp", "body": { "params": { "arguments": { "domain": "gone.test" } } } },
      "answer": { "json": { "jsonrpc": "2.0", "id": 2, "result": { "content": [], "structuredContent": { "name": null } } } } },
    { "name": "wrong",
      "request": { "method": "POST", "url": "https://tools.zeta.test/mcp", "body": { "params": { "arguments": { "domain": "wrong" } } } },
      "answer": { "json": { "jsonrpc": "2.0", "id": 2, "error": { "code": -32602, "message": "domain must be a domain" } } } },
    { "name": "failing",
      "request": { "method": "POST", "url": "https://tools.zeta.test/mcp", "body": { "params": { "arguments": { "domain": "fail.test" } } } },
      "answer": { "json": { "jsonrpc": "2.0", "id": 2, "result": { "isError": true, "content": [{ "type": "text", "text": "upstream down" }] } } } },
    { "name": "down",
      "request": { "method": "POST", "url": "https://tools.zeta.test/mcp", "body": { "params": { "arguments": { "domain": "down.test" } } } },
      "answer": { "status": 503, "text": "" } },
    { "name": "slow",
      "request": { "method": "POST", "url": "https://tools.zeta.test/mcp", "body": { "params": { "arguments": { "domain": "slow.test" } } } },
      "answer": { "reason": "timed_out" } }
  ]
}"#;

const LOCKED: &str = r#"{
  "about": "A made-up tool server that wants a key.",
  "exchanges": [
    { "name": "greeting", "request": { "method": "POST", "url": "https://tools.zeta.test/mcp" }, "answer": { "status": 401 } }
  ]
}"#;

fn catalog() -> Catalog {
    let files = [
        ("providers/zeta/provider.yaml", PROVIDER),
        ("providers/zeta/tools/lookup.yaml", TOOL),
    ];
    let files = files.map(|(path, text)| (path.to_owned(), text.to_owned()));
    let (catalog, problems) = read_files(files);
    assert_eq!(problems, Vec::new());
    catalog
}

fn lookup(catalog: &Catalog, domain: &str) -> RunRequest {
    let tool = catalog.tools.get("zeta.lookup").unwrap().clone();
    RunRequest {
        provider: catalog.provider_of(&tool).unwrap().clone(),
        tool,
        job: None,
        input: serde_json::from_value::<Map<String, Value>>(json!({ "domain": domain })).unwrap(),
        open: Map::new(),
        keys: Keys::default(),
        place: Place::First,
        keep_raw: false,
        rates: Rates::default(),
    }
}

fn result(answer: &RunAnswer) -> Value {
    let Outcome::Found(found) = &answer.outcome else {
        return Value::Null;
    };
    found.job.clone().unwrap_or_default()
}

#[test]
fn the_plugin_registers_a_runner() {
    assert_eq!(registration_problems(&ToolsMcp), Vec::<String>::new());
    assert_eq!(ToolsMcp.manifest().id.as_str(), "ever.tools.mcp");
}

#[tokio::test]
async fn a_run_greets_the_server_then_calls_its_tool_in_the_session() {
    let catalog = catalog();
    let recorded = Arc::new(Recorded::from_files(&[EXCHANGES]));
    let runner = McpRunner::new(recorded.clone(), BTreeMap::new());
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    let answer = runner
        .run(&call, lookup(&catalog, "roe.test"))
        .await
        .unwrap();
    assert_eq!(
        result(&answer),
        json!({ "name": "Roe Bakery", "employees": 12 })
    );
    assert_eq!(answer.calls, 3);
    assert_eq!(recorded.unanswered(), Vec::<String>::new());
    let gone = runner
        .run(&call, lookup(&catalog, "gone.test"))
        .await
        .unwrap();
    assert_eq!(gone.outcome, Outcome::Nothing, "a miss is no failure");
    let priced = runner
        .price(&call, lookup(&catalog, "roe.test"))
        .await
        .unwrap();
    assert_eq!(priced.most.usd, Some(0.0));
    assert_eq!(recorded.asked().len(), 6, "a price calls nobody");
}

/// The exchanges of a server whose greeting or tool call gets this answer.
fn answering(method: &str, answer: &Value) -> Recorded {
    let mut book: Value = serde_json::from_str(EXCHANGES).unwrap();
    let ours = json!({
        "name": "ours",
        "request": { "method": "POST", "url": "https://tools.zeta.test/mcp", "body": { "method": method } },
        "answer": answer
    });
    book["exchanges"].as_array_mut().unwrap().insert(0, ours);
    Recorded::from_files(&[&book.to_string()])
}

async fn code_of(method: &str, answer: Value) -> String {
    let recorded = answering(method, &answer);
    let runner = McpRunner::new(Arc::new(recorded), BTreeMap::new());
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    let run = runner.run(&call, lookup(&catalog(), "roe.test")).await;
    run.unwrap_err().code.into_owned()
}

#[tokio::test]
async fn an_answer_to_the_call_of_a_tool_says_whether_the_tool_may_have_run() {
    let cases = [
        (json!({ "status": 425 }), TOO_MANY_REQUESTS),
        (json!({ "status": 429 }), TOO_MANY_REQUESTS),
        (json!({ "status": 408 }), "outcome_unknown"),
        (json!({ "status": 500 }), "outcome_unknown"),
        (json!({ "status": 504 }), "outcome_unknown"),
        (json!({ "status": 307 }), "outcome_unknown"),
        (json!({ "text": "<html>" }), BROKEN_ANSWER),
        (json!({ "reason": "connection_closed" }), "outcome_unknown"),
        (json!({ "reason": "connection_refused" }), NOT_REACHED),
    ];
    for (answer, code) in cases {
        let given = code_of("tools/call", answer.clone()).await;
        assert_eq!(given, code, "{answer}");
    }
}

#[tokio::test]
async fn a_greeting_that_goes_wrong_leaves_nothing_unknown() {
    let cases = [
        (json!({ "text": "<html>" }), PROVIDER_FAILED),
        (json!({ "status": 408 }), PROVIDER_FAILED),
        (json!({ "reason": "too_large" }), PROVIDER_FAILED),
        (json!({ "reason": "name_not_found" }), NOT_REACHED),
    ];
    for (answer, code) in cases {
        let given = code_of("initialize", answer.clone()).await;
        assert_eq!(given, code, "the tool was not called: {answer}");
    }
}

#[tokio::test]
async fn each_refusal_of_the_server_has_its_meaning() {
    let catalog = catalog();
    let runner = McpRunner::new(
        Arc::new(Recorded::from_files(&[EXCHANGES])),
        BTreeMap::new(),
    );
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    let wrong = runner
        .run(&call, lookup(&catalog, "wrong"))
        .await
        .unwrap_err();
    assert_eq!(wrong.code, INPUT_REFUSED);
    let failing = runner
        .run(&call, lookup(&catalog, "fail.test"))
        .await
        .unwrap_err();
    assert_eq!(
        (failing.code.as_ref(), failing.log.as_str()),
        (PROVIDER_FAILED, "the tool says it failed: upstream down")
    );
    let slow = runner
        .run(&call, lookup(&catalog, "slow.test"))
        .await
        .unwrap_err();
    assert_eq!(
        slow.code, "outcome_unknown",
        "a tool call that may have been made is never made again"
    );
    let down = runner
        .run(&call, lookup(&catalog, "down.test"))
        .await
        .unwrap_err();
    assert_eq!(
        down.code, "outcome_unknown",
        "a server that fails during the call of its tool may have run it"
    );
    let locked = McpRunner::new(Arc::new(Recorded::from_files(&[LOCKED])), BTreeMap::new());
    let refused = locked
        .run(&call, lookup(&catalog, "roe.test"))
        .await
        .unwrap_err();
    assert_eq!(
        (refused.code.as_ref(), refused.kind),
        (KEY_REFUSED, Failure::Halt)
    );
    let mut over_http = lookup(&catalog, "roe.test");
    over_http.tool.runs = ever_pinler_catalog_api::Runs::Http;
    let refused = runner.run(&call, over_http).await.unwrap_err();
    assert_eq!(refused.code, REFUSED);
}
