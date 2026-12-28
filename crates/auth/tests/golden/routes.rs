// SPDX-License-Identifier: Apache-2.0
//! The routes of the golden file, each with the marks the old one had.

use std::collections::BTreeMap;

use axum::Router;
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use ever_pinler_auth::{Guard, SignedIn};
use ever_pinler_core::access::{AccessRule, CredentialNeed};
use ever_pinler_core::name::ScopeName;
use ever_pinler_core::principal::Principal;
use ever_pinler_http::{OperationPolicy, Operations, POLICY_EXTENSION, TOOL_EXTENSION};
use ever_pinler_plugin_api::tool::ToolPolicy;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::GUARD;

/// What the guard left on a request it let through.
#[derive(Clone)]
pub struct Put(pub Option<Principal>);

#[derive(Deserialize)]
struct File {
    routes: BTreeMap<String, Marks>,
}

/// The marks of one old route.
#[derive(Deserialize)]
struct Marks {
    guard: String,
    integration_access: Option<String>,
    account_required: Option<Mark>,
    open_to_viewers: bool,
    owners_only: bool,
    demo_unavailable: Option<Mark>,
}

/// A mark of a route, or one it took over from its group.
#[derive(Deserialize)]
struct Mark {
    value: String,
}

impl Marks {
    fn rule(self) -> AccessRule {
        let mut rule = if self.owners_only {
            AccessRule::owners()
        } else {
            AccessRule::signed_in()
        };
        if self.guard.starts_with("free tools") {
            rule = rule.credential(CredentialNeed::Optional);
        }
        if let Some(scope) = self.integration_access {
            rule = rule.integration(ScopeName::parse(scope).expect("a scope"));
        }
        if let Some(Mark { value }) = self.account_required {
            rule = rule.account_to(value);
        }
        if let Some(Mark { value }) = self.demo_unavailable {
            rule = rule.not_in_demo(value);
        }
        if self.open_to_viewers {
            rule = rule.viewers_too();
        }
        rule
    }
}

async fn say_who(caller: Option<SignedIn>) -> Response {
    let mut answer = ().into_response();
    let put = Put(caller.map(|SignedIn(principal)| principal));
    answer.extensions_mut().insert(put);
    answer
}

/// Every route of the file with the rule of its marks.
pub fn rules() -> Vec<(String, AccessRule)> {
    let File { routes } = serde_json::from_str(GUARD).expect("the routes of the file");
    let rules = routes
        .into_iter()
        .map(|(route, marks)| (route, marks.rule()));
    rules.collect()
}

/// Every route of the file behind a guard, for every method a case uses.
pub fn behind(guard: &Guard) -> Router {
    behind_these(guard, rules())
}

/// These routes behind a guard, for every method.
pub fn behind_these(guard: &Guard, rules: Vec<(String, AccessRule)>) -> Router {
    let mut paths = Map::new();
    let mut router = Router::new();
    for (route, rule) in rules {
        let policy = OperationPolicy::new(rule, ToolPolicy::exempt("a test"));
        let mut operation = json!({ "operationId": route, "responses": {} });
        operation[POLICY_EXTENSION] = json!(policy);
        operation[TOOL_EXTENSION] = json!(policy.tool);
        let methods = ["get", "post", "put", "patch", "delete", "options"];
        let item: Map<String, Value> = methods
            .into_iter()
            .map(|method| (method.to_owned(), operation.clone()))
            .collect();
        let path = format!("/{route}");
        router = router.route(&path, any(say_who));
        paths.insert(path, Value::Object(item));
    }
    let document = json!({
        "openapi": "3.1.0",
        "info": { "title": "", "version": "" },
        "paths": paths,
    });
    let document = serde_json::from_value(document).expect("a document");
    guard.around(router, Operations::of(&document, None))
}
