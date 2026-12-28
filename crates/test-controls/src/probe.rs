// SPDX-License-Identifier: Apache-2.0
//! The probe of the guard: one operation for every way the marks of a route combine, for `GET` and `POST`, each
//! answering with the caller the guard let through. A test of a running server sends every kind of credential to every
//! one of them and reads what the guard decided.

use axum::Router;
use axum::extract::MatchedPath;
use axum::response::Json;
use axum::routing::any;
use ever_pinler_auth::{Guard, SignedIn};
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::name::ScopeName;
use ever_pinler_core::principal::{CallerKind, Principal, Role};
use ever_pinler_http::{OperationPolicy, Operations, POLICY_EXTENSION, TOOL_EXTENSION};
use ever_pinler_plugin_api::tool::ToolPolicy;
use serde::Serialize;
use serde_json::{Map, Value, json};
use utoipa::openapi::OpenApi;

/// Where the probe answers.
pub const PROBE: &str = "/v1/test/probe";

const READ: ScopeName = ScopeName::from_static("read");
const RESEARCH: ScopeName = ScopeName::from_static("research");
const ACCOUNTS: &str = "The demo cannot store provider keys or connect accounts. Open your own workspace to connect a provider.";
const FREE_TOOLS: &str = "The demo does not run the free tools. Use them on the Pinler website.";

/// Every combination, by the name of its address.
fn combinations() -> [(&'static str, AccessRule); 15] {
    let signed_in = AccessRule::signed_in;
    let owners = AccessRule::owners;
    let free = || AccessRule::anyone().not_in_demo(FREE_TOOLS);
    [
        ("plain", signed_in()),
        ("read", signed_in().integration(READ)),
        ("research", signed_in().integration(RESEARCH)),
        ("account", signed_in().account_to("invite people")),
        ("viewers", signed_in().viewers_too()),
        ("owners", owners()),
        ("owners-viewers", owners().viewers_too()),
        ("owners-account", owners().account_to("connect a provider")),
        ("read-owners", owners().integration(READ)),
        (
            "read-account",
            signed_in()
                .integration(READ)
                .account_to("share the results report"),
        ),
        ("demo", signed_in().not_in_demo(ACCOUNTS)),
        (
            "demo-account",
            signed_in()
                .account_to("connect a provider")
                .not_in_demo(ACCOUNTS),
        ),
        ("free-read", free().integration(READ)),
        ("free-viewers", free().integration(READ).viewers_too()),
        ("free-plain", free()),
    ]
}

/// The addresses of the probe, for a test that tries each.
#[must_use]
pub fn probe_addresses() -> Vec<String> {
    let names = combinations().map(|(name, _)| format!("{PROBE}/{name}"));
    names.to_vec()
}

/// The caller as the probe tells it.
#[derive(Debug, Serialize)]
struct Seen {
    probe: String,
    caller: Option<CallerKind>,
    workspace: Option<String>,
    role: Option<Role>,
    scopes: Vec<String>,
    visitor: bool,
}

async fn tell(path: MatchedPath, caller: Option<SignedIn>) -> Json<Seen> {
    let principal = caller.map(|SignedIn(principal)| principal);
    let scopes = principal.as_ref().and_then(|one| one.scopes());
    let scopes = scopes
        .into_iter()
        .flatten()
        .map(|scope| scope.as_str().to_owned());
    Json(Seen {
        probe: path.as_str().to_owned(),
        caller: principal.as_ref().map(Principal::kind),
        workspace: principal
            .as_ref()
            .map(|one| one.workspace.name.as_str().to_owned()),
        role: principal.as_ref().and_then(Principal::role),
        scopes: scopes.collect(),
        visitor: principal
            .as_ref()
            .is_some_and(|one| one.visitor_ends_at().is_some()),
    })
}

/// The probe behind this guard. It declares its operations to the guard alone, so they stay out of the API document.
pub fn probe(guard: &Guard) -> Router {
    let mut paths = Map::new();
    let mut router = Router::new();
    for (name, rule) in combinations() {
        let policy =
            OperationPolicy::new(rule, ToolPolicy::exempt("It is the probe of the guard."));
        let path = format!("{PROBE}/{name}");
        let operation = |method: &str| {
            let mut operation =
                json!({ "operationId": format!("probe-{method}-{name}"), "responses": {} });
            operation[POLICY_EXTENSION] = json!(policy);
            operation[TOOL_EXTENSION] = json!(policy.tool);
            (method.to_owned(), operation)
        };
        let item: Map<String, Value> = ["get", "post"].into_iter().map(operation).collect();
        router = router.route(&path, any(tell));
        paths.insert(path, Value::Object(item));
    }
    let document =
        json!({ "openapi": "3.1.0", "info": { "title": "", "version": "" }, "paths": paths });
    let document: Option<OpenApi> = serde_json::from_value(document).ok();
    let operations = document.map(|document| Operations::of(&document, None));
    guard.around(router, operations.unwrap_or_default())
}
