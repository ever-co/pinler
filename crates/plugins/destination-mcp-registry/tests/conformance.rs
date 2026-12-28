// SPDX-License-Identifier: Apache-2.0
//! The plugin passes the suite of its contract over a made-up registry: a server it lists, one its maker took back, one
//! it never had and one it fails on.
#![expect(clippy::panic, reason = "a test stops where it fails")]

use std::sync::Arc;

use ever_pinler_core::contract::Failure;
use ever_pinler_destination_api::testing::conformance::{self, Bench, Case, Cases, World};
use ever_pinler_destination_api::testing::made_up::{
    change, playbook, read, receipt, send, target,
};
use ever_pinler_destination_api::{
    CheckAsked, DestinationMethod, HandoffAsked, PreparedChange, Question, Reply, Standing, Stands,
    TargetRead,
};
use ever_pinler_destinations::methods::RegistryMethod;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_destination_mcp_registry::McpRegistry;
use serde_json::json;

/// The registry itself.
struct Registry;

fn page(name: &str) -> String {
    format!(
        "https://registry.modelcontextprotocol.io/v0.1/servers/io.github.example-org%2F{name}/versions/latest"
    )
}

impl World for Registry {
    fn answer(&self, question: &Question) -> Reply {
        let Question::Get { url } = question else {
            panic!("it reads addresses only: {question:?}");
        };
        let status = |word: &str| {
            let official = json!({ "status": word });
            let meta = json!({ "io.modelcontextprotocol.registry/official": official });
            json!({ "_meta": meta }).to_string()
        };
        let (code, body) = if *url == page("pg-bridge") {
            (200, status("active"))
        } else if *url == page("taken-back") {
            (200, status("deleted"))
        } else if *url == page("broken") {
            (500, String::new())
        } else {
            (404, String::new())
        };
        Ok(json!({ "status": code, "body": body }))
    }

    fn changes(&self, _: &Question) -> bool {
        false
    }
}

fn server(name: &str) -> PreparedChange {
    let registry =
        json!({ "api": "mcp-registry", "name": format!("io.github.example-org/{name}") });
    change("registry-api", &json!({ "registry": registry }))
}

fn check(name: &str) -> CheckAsked {
    read(json!({
        "change": server(name),
        "receipt": { "kind": "listing", "url": page(name) },
        "site": null,
        "product": null,
        "heard": [],
    }))
}

fn cases() -> Cases {
    let of_servers =
        playbook(&json!({ "method": "registry-api", "registry": { "api": "mcp-registry" } }));
    let exists = |exists: bool| TargetRead {
        exists,
        ..TargetRead::default()
    };
    let missing = |reason: &str, name: &str| {
        let sentence = format!("The registry does not list io.github.example-org/{name} yet.");
        let missing = Standing::at(Stands::Missing).reason(reason);
        missing.url(page(name)).note(sentence)
    };
    let own = page("pg-bridge");
    let sentence =
        format!("Give the registry address of io.github.example-org/pg-bridge, such as {own}.");
    let name = "io.github.example-org/pg-bridge";
    let steps = json!({
        "steps": [
            "Install mcp-publisher from the registry's releases if this machine does not have it.",
            format!("In the server's repository, add the ownership marker for {name}: \"mcpName\": \"{name}\" in package.json for npm, a line \"mcp-name: {name}\" in the README for PyPI, or the registry's name label on a container image. Publish that release."),
            "Run mcp-publisher init in the repository, then set name, description, repository and websiteUrl in server.json to the prepared content. Keep the version and packages it filled in from the release.",
            "Run mcp-publisher login github and sign in with the GitHub account that owns the repository, then run mcp-publisher publish.",
            format!("Call record_submission_result with {own}."),
        ],
        "link": null,
    });
    Cases {
        targets: vec![
            Case::new(
                "a server it lists",
                target(&of_servers, "pg-bridge"),
                exists(true),
            ),
            Case::new(
                "one taken back",
                target(&of_servers, "taken-back"),
                exists(false),
            ),
            Case::new(
                "a new one",
                target(&of_servers, "new-server"),
                exists(false),
            ),
            Case::failing("it fails", target(&of_servers, "broken"), Failure::Retry),
        ],
        receipts: vec![
            receipt(
                "its own address",
                server("pg-bridge"),
                &own,
                None,
                Ok(json!({ "kind": "listing", "url": own })),
            ),
            receipt(
                "another server",
                server("pg-bridge"),
                &page("other"),
                None,
                Err(&sentence),
            ),
        ],
        handoffs: vec![Case::new(
            "a server",
            HandoffAsked {
                change: server("pg-bridge"),
            },
            read(steps),
        )],
        not_sent: Some(send(server("pg-bridge"), "pinler/add-pg-bridge")),
        checks: vec![
            Case::new(
                "listed",
                check("pg-bridge"),
                Standing::at(Stands::Listed).reason("active").url(&own),
            ),
            Case::new(
                "taken back",
                check("taken-back"),
                missing("deleted", "taken-back"),
            ),
            Case::new(
                "never there",
                check("new-server"),
                missing("missing", "new-server"),
            ),
            Case::failing("it fails", check("broken"), Failure::Retry),
        ],
        ..Cases::default()
    }
}

/// The plugin with the other side of the suite.
struct Tested;

impl Bench for Tested {
    fn manifest(&self) -> Manifest {
        McpRegistry.manifest()
    }

    fn method(&self) -> Arc<dyn DestinationMethod> {
        Arc::new(RegistryMethod::at(""))
    }

    fn world(&self) -> Arc<dyn World> {
        Arc::new(Registry)
    }

    fn cases(&self) -> Cases {
        cases()
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_way_into_a_destination() {
    conformance::method(&Tested).await;
}
