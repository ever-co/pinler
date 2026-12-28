// SPDX-License-Identifier: Apache-2.0
//! Who calls, what runs here, and what an agent can use.

use axum::http::StatusCode;
use ever_pinler_core::async_trait;
use ever_pinler_mod_platform::PlatformModule;
use ever_pinler_module_api::{Module, module_problems};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::tool::{ToolCalls, ToolRefusal, ToolStep};
use ever_pinler_test_utils::two_workspaces;
use serde_json::{Map, Value, json};
use url::Url;

use crate::support::{Running, start};

#[test]
fn the_module_fits_together() {
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    let problems = module_problems(&PlatformModule, &platform);
    assert_eq!(problems, Vec::<String>::new());
}

#[tokio::test]
async fn every_caller_learns_who_it_is() {
    let running = start().await;
    let id = "00000000-0000-0000-0000-000000000005";
    let me = async |kind: &str| {
        let caller = format!("{kind} acme");
        running.done(&caller, "GET me", None).await
    };
    let local = json!({
        "workspace": { "id": two_workspaces()[0].id, "name": "acme", "kind": "team" },
        "caller": "local_owner",
        "role": "owner",
        "scopes": [],
        "personId": null,
        "expiresAt": null,
    });
    assert_eq!(me("local").await, local);
    for (kind, caller, role, person) in [
        ("operator", "operator_key", Value::Null, Value::Null),
        ("editor", "account", json!("editor"), json!(id)),
        ("demo", "demo_role", Value::Null, Value::Null),
    ] {
        let mut expected = local.clone();
        expected["caller"] = json!(caller);
        expected["role"] = role;
        expected["personId"] = person;
        assert_eq!(me(kind).await, expected);
    }
    assert_eq!(me("key").await["scopes"], json!(["read"]));
    let visitor = me("visitor").await;
    assert_eq!(visitor["caller"], "visitor");
    assert_eq!(visitor["expiresAt"], "2026-03-16T09:00:00Z");
}

#[tokio::test]
async fn whoever_runs_the_installation_reads_what_fills_each_contract() {
    let running = start().await;
    let report = running.done("operator acme", "GET seams", None).await;
    let modules = report["modules"].as_array().expect("a list");
    assert_eq!(modules.len(), 3);
    assert_eq!(report["leftOut"], json!([]));
    assert_eq!(report["refused"], json!({}));
    let seams = json!([
        {
            "contract": "mail@1",
            "kind": "provider",
            "variable": "PINLER_MAIL_PROVIDER",
            "parts": [{ "part": "example.mail", "state": "works", "why": null }],
        },
        {
            "contract": "notes@1",
            "kind": "service",
            "variable": null,
            "parts": [{ "part": "notes", "state": "works", "why": null }],
        },
        {
            "contract": "search@1",
            "kind": "connection",
            "variable": null,
            "parts": [{ "part": "example.search", "state": "workspace_account", "why": null }],
        },
    ]);
    assert_eq!(report["seams"], seams);
    for kind in ["owner", "viewer", "key", "demo"] {
        let caller = format!("{kind} acme");
        let (status, _) = running.send(&caller, "GET seams", None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{caller}");
    }
}

async fn tools(running: &Running, caller: &str) -> Vec<String> {
    let tools = running.done(caller, "GET tools", None).await;
    let tools = tools.as_array().expect("a list").iter();
    let names = tools.filter_map(|tool| tool["name"].as_str());
    let mut names: Vec<String> = names.map(ToOwned::to_owned).collect();
    names.sort();
    names
}

async fn tool(running: &Running, name: &str) -> Value {
    let tools = running.done("owner acme", "GET tools", None).await;
    let mut tools = tools.as_array().expect("a list").iter();
    let found = tools.find(|tool| tool["name"] == name);
    found.expect("the tool").clone()
}

#[tokio::test]
async fn an_agent_reads_the_tools_it_may_use() {
    let running = start().await;
    let reads = ["list_modules", "list_plugins", "who_am_i"];
    assert_eq!(tools(&running, "key acme").await, reads);
    assert_eq!(tools(&running, "viewer acme").await, reads);
    assert_eq!(tools(&running, "visitor acme").await, ["who_am_i"]);
    let all = [
        "connect_plugin",
        "disconnect_plugin",
        "disconnect_plugin_account",
        "list_modules",
        "list_plugins",
        "list_seams",
        "save_plugin_settings",
        "switch_module",
        "switch_plugin",
        "who_am_i",
    ];
    assert_eq!(tools(&running, "operator acme").await, all);
    assert_eq!(tools(&running, "owner acme").await.len(), all.len() - 1);
}

#[tokio::test]
async fn a_tool_says_how_it_is_called() {
    let running = start().await;
    let mut switch = tool(&running, "switch_module").await;
    let description = switch["description"].take();
    let description = description.as_str().expect("a text");
    assert!(description.starts_with("Switch a module"), "{description}");
    let note = switch["note"].take();
    assert_eq!(note["input"]["rename"], json!({ "path.id": "moduleId" }));
    let expected = json!({
        "name": "switch_module",
        "description": null,
        "module": "platform",
        "hints": { "readOnly": false, "destructive": false, "idempotent": true },
        "inputSchema": {
            "type": "object",
            "properties": {
                "moduleId": { "type": "string", "description": "The id of the module." },
                "on": { "type": "boolean", "description": "Whether it is on from now." },
            },
            "required": ["moduleId", "on"],
        },
        "operation": {
            "id": "switchModule",
            "method": "PATCH",
            "path": "/v1/platform/modules/{id}",
        },
        "note": null,
    });
    assert_eq!(switch, expected);
}

/// Answers the list of plugins from a running module, as the tool server does.
struct Calls<'a>(&'a Running, Option<Url>);

#[async_trait]
impl ToolCalls for Calls<'_> {
    async fn call(&self, operation: &str, _: Map<String, Value>) -> Result<Value, ToolRefusal> {
        assert_eq!(operation, "listPlugins");
        Ok(self.0.done("owner acme", "GET plugins", None).await)
    }

    fn public_url(&self) -> Option<&Url> {
        self.1.as_ref()
    }
}

#[tokio::test]
async fn an_agent_gets_a_link_and_never_takes_a_secret() {
    let running = start().await;
    let connect = tool(&running, "connect_plugin").await;
    let offered = connect["inputSchema"]["properties"].as_object();
    let offered: Vec<&String> = offered.expect("members").keys().collect();
    assert_eq!(offered, ["pluginId"]);

    let handler = PlatformModule.tool_handlers().remove(0).handler;
    let ask = async |id: &str, app: Option<&str>| {
        let app = app.map(|app| Url::parse(app).expect("an address"));
        let input = json!({ "pluginId": id });
        let input = input.as_object().expect("an object").clone();
        handler.run(input, &Calls(&running, app)).await
    };
    let page = "settings/modules#plugin-example.search";
    for (app, url) in [
        ("https://app.example.com", "https://app.example.com/"),
        ("https://example.com/pinler/", "https://example.com/pinler/"),
    ] {
        let Ok(ToolStep::Answer(answer)) = ask("example.search", Some(app)).await else {
            panic!("no answer");
        };
        assert_eq!(answer["pluginId"], "example.search");
        assert_eq!(answer["url"], format!("{url}{page}"));
    }
    let Ok(ToolStep::Answer(answer)) = ask("example.search", None).await else {
        panic!("no answer");
    };
    assert_eq!(answer["url"], Value::Null);
    let next = answer["next"].as_str().expect("a sentence");
    assert!(next.starts_with("Ask a person"), "{next}");
    let refused = ask("example.mail", None).await.expect_err("no account");
    assert!(refused.0.contains("takes no account"), "{refused}");
    assert!(ask("nothing", None).await.is_err());
}
