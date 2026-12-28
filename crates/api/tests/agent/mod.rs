// SPDX-License-Identifier: Apache-2.0
//! An agent at the tool server of a module: every call comes with the operator key of the first workspace, and reaches
//! the module over the protocol of agent tools.

use std::collections::HashMap;
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::http::request::Parts;
use ever_pinler_auth::{CredentialProvider, Grants, Guard, GuardParts};
use ever_pinler_core::access::{CredentialNeed, ScopeDecl};
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::SystemClock;
use ever_pinler_core::name::ScopeName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{AllOn, OtherOrigins, RateLimits};
use ever_pinler_mcp::ToolServer;
use ever_pinler_module_api::{Module, tools_of};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};
use tower::ServiceExt as _;

/// Every caller is the operator key of the first workspace.
struct Operator;

#[async_trait]
impl CredentialProvider for Operator {
    async fn resolve(&self, _: &Parts, _: &CredentialNeed) -> Result<Option<Principal>, Problem> {
        let [acme, _] = two_workspaces();
        Ok(Some(operator_of(&acme)))
    }
}

/// The guard of the API with the two scopes of integration keys and no limits.
fn guard() -> Guard {
    let read = ScopeName::from_static("read");
    let scope = |name: &'static str, includes: Vec<ScopeName>| ScopeDecl {
        name: ScopeName::from_static(name),
        title: name.to_owned(),
        includes,
    };
    let scopes = vec![scope("read", Vec::new()), scope("research", vec![read])];
    Guard::new(GuardParts {
        provider: Arc::new(Operator),
        grants: Grants::new(scopes, Vec::new()),
        switches: Arc::new(AllOn),
        limits: RateLimits::new(HashMap::new(), Arc::new(SystemClock)),
        origins: OtherOrigins::new(Vec::new()),
        demo: false,
        body_bytes: 64 * 1024,
    })
}

pub(crate) struct Agent(Router);

impl Agent {
    /// One that has the tools of this module, whose calls these routes answer.
    pub(crate) fn new(module: &dyn Module, api: Router) -> Self {
        let (tools, problems) = tools_of(module);
        assert_eq!(problems, Vec::<String>::new(), "the tools of the module");
        let server = ToolServer {
            api,
            tools,
            provider: Arc::new(Operator),
            guard: guard(),
            switches: Arc::new(AllOn),
            origins: Vec::new(),
        };
        Self(server.router())
    }

    /// Calls a tool and gives back the text it answered, and whether that is an error.
    pub(crate) async fn call(&self, tool: &str, input: &Value) -> (String, bool) {
        let params = json!({ "name": tool, "arguments": input });
        let asked = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params });
        let request = Request::post("/mcp")
            .header("accept", "application/json, text/event-stream")
            .header("content-type", "application/json")
            .header("authorization", "Bearer operator")
            .body(Body::from(asked.to_string()))
            .expect("a request");
        let answer = self.0.clone().oneshot(request).await.expect("an answer");
        let body = to_bytes(answer.into_body(), usize::MAX).await;
        let body: Value = serde_json::from_slice(&body.expect("a body")).expect("JSON");
        let result = &body["result"];
        let text = result["content"][0]["text"].as_str().expect("a text");
        (text.to_owned(), result["isError"] == true)
    }
}
