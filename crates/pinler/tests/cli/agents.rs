// SPDX-License-Identifier: Apache-2.0
//! Agents with the built program: the MCP bridge, and the settings and the skill it writes.

use std::fs;

use serde_json::{Value, json};

use super::support::{KEY, Pinler, Reply, StandIn};

fn tools() -> StandIn {
    StandIn::start(|seen| {
        if seen.path != "/mcp" {
            return None;
        }
        let body = seen.body.clone().unwrap_or_default();
        let id = body.get("id").cloned();
        Some(match body["method"].as_str() {
            Some("initialize") => Reply::json(
                200,
                &json!({ "jsonrpc": "2.0", "id": id, "result": { "serverInfo": { "name": "pinler" } } }),
            ),
            Some("tools/list") => {
                let answer = json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": [{ "name": "list_projects" }] } });
                Reply::text(
                    200,
                    "text/event-stream",
                    format!("event: message\ndata: {answer}\n\n"),
                )
            }
            _ => Reply::text(202, "application/json", ""),
        })
    })
}

#[test]
fn the_bridge_passes_messages_with_the_key_of_the_sign_in() {
    let server = tools();
    let pinler = Pinler::signed_in(&server.address);
    let messages = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
    ];
    let lines: Vec<String> = messages.iter().map(|one| format!("{one}\n")).collect();
    let input = lines.concat();
    let ran = pinler.with(&["mcp"], &[], Some(&input));
    assert_eq!(ran.code, 0, "{}", ran.all());
    let mut answers: Vec<Value> = ran
        .out
        .lines()
        .map(|line| serde_json::from_str(line).expect("JSON"))
        .collect();
    answers.sort_by_key(|one| one["id"].as_u64());
    assert_eq!(answers.len(), 2, "{}", ran.out);
    assert_eq!(answers[0]["result"]["serverInfo"]["name"], "pinler");
    assert_eq!(answers[1]["result"]["tools"][0]["name"], "list_projects");
    let sent: Vec<_> = server
        .seen()
        .into_iter()
        .filter(|seen| seen.path == "/mcp")
        .collect();
    assert_eq!(sent.len(), 3);
    assert!(
        sent.iter()
            .all(|seen| seen.header("authorization") == Some(&*format!("Bearer {KEY}")))
    );
    assert!(!ran.all().contains(KEY));
}

#[test]
fn a_refusal_is_an_answer_the_agent_understands() {
    let server = StandIn::start(|seen| (seen.path == "/mcp").then(|| Reply::refused(403, "No.")));
    let pinler = Pinler::signed_in(&server.address);
    let ran = pinler.with(
        &["mcp"],
        &[],
        Some("{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"tools/list\"}\nnot json\n"),
    );
    assert_eq!(ran.code, 0, "{}", ran.all());
    let mut answers: Vec<Value> = ran
        .out
        .lines()
        .map(|line| serde_json::from_str(line).expect("JSON"))
        .collect();
    answers.sort_by_key(|one| one["id"].as_u64());
    assert_eq!(answers[0]["error"]["code"], -32700);
    assert_eq!(answers[1]["id"], 7);
    assert!(
        answers[1]["error"]["message"]
            .as_str()
            .is_some_and(|text| text.contains("may not use"))
    );
}

#[test]
fn the_bridge_needs_a_sign_in() {
    let pinler = Pinler::new("http://127.0.0.1:9");
    let ran = pinler.with(&["mcp"], &[], Some(""));
    assert_eq!(ran.code, 3, "{}", ran.all());
}

#[test]
fn the_settings_of_an_agent_get_pinler_and_keep_the_rest() {
    let pinler = Pinler::new("http://127.0.0.1:9");
    let home = pinler.folder.path().join("home");
    fs::create_dir_all(&home).expect("a home");
    let settings = home.join(".claude.json");
    fs::write(
        &settings,
        "{\n  \"theme\": \"dark\",\n  \"numStartups\": 4\n}\n",
    )
    .expect("written");
    let refused = pinler.run(&["mcp", "install", "claude-code"]);
    assert_eq!(refused.code, 4, "{}", refused.all());
    assert!(
        fs::read_to_string(&settings)
            .expect("there")
            .ends_with("\"numStartups\": 4\n}\n")
    );
    let ran = pinler.run(&["mcp", "install", "claude-code", "--yes", "--json"]);
    assert_eq!(ran.code, 0, "{}", ran.all());
    let written = fs::read_to_string(&settings).expect("there");
    assert!(written.starts_with("{\n  \"mcpServers\": {"), "{written}");
    assert!(
        written.contains("\"theme\": \"dark\",\n  \"numStartups\": 4\n}"),
        "{written}"
    );
    let read: Value = serde_json::from_str(&written).expect("JSON");
    assert_eq!(read["mcpServers"]["pinler"]["args"], json!(["mcp"]));
    let command = read["mcpServers"]["pinler"]["command"]
        .as_str()
        .expect("a command");
    assert!(!command.starts_with(r"\\?\"), "{command}");
    let again = pinler.run(&["mcp", "install", "claude-code", "--json"]);
    assert_eq!(again.json()["changed"], false);
}

#[test]
fn codex_cursor_and_others_get_theirs() {
    let pinler = Pinler::new("http://127.0.0.1:9");
    let home = pinler.folder.path().join("home");
    for agent in ["codex", "cursor"] {
        let ran = pinler.run(&["mcp", "install", agent, "--yes"]);
        assert_eq!(ran.code, 0, "{agent}: {}", ran.all());
    }
    let codex = fs::read_to_string(home.join(".codex").join("config.toml")).expect("written");
    assert!(
        codex.starts_with("[mcp_servers.pinler]\ncommand = "),
        "{codex}"
    );
    let cursor = fs::read_to_string(home.join(".cursor").join("mcp.json")).expect("written");
    assert!(cursor.contains("\"pinler\""));
    let snippet = pinler.run(&["mcp", "install", "json", "--json"]).json();
    assert_eq!(snippet["mcpServers"]["pinler"]["args"], json!(["mcp"]));
    let skill = pinler.run(&["skill", "install", "cursor", "--yes"]);
    assert_eq!(skill.code, 0, "{}", skill.all());
    let written = fs::read_to_string(
        home.join(".cursor")
            .join("skills")
            .join("pinler")
            .join("SKILL.md"),
    )
    .expect("written");
    assert!(written.starts_with("---\nname: pinler"));
    assert!(!super::support::everything_in(&home).contains(KEY));
}
