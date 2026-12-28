// SPDX-License-Identifier: Apache-2.0
//! A tool server with the 243 recorded tools, keys that answer as the record says, and an API that answers what a test
//! asks it to.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::request::Parts;
use axum::http::{Method, Request, header};
use axum::response::Response;
use ever_pinler_auth::{CredentialProvider, Grants, Guard, GuardParts};
use ever_pinler_core::access::{AccessRule, CredentialNeed, ScopeDecl};
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::SystemClock;
use ever_pinler_core::id::KeyId;
use ever_pinler_core::name::{ModuleId, ScopeName, ToolName};
use ever_pinler_core::principal::{Caller, Principal, WorksFor};
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{AllOn, OtherOrigins, RateClass, RateLimits, RunFor, RunPass};
use ever_pinler_mcp::ToolServer;
use ever_pinler_module_api::{AgentTool, ToolOperation};
use ever_pinler_plugin_api::tool::{ToolHints, ToolNote};
use ever_pinler_test_utils::two_workspaces;
use serde_json::Value;
use tower::ServiceExt as _;
use uuid::Uuid;

/// What the check of a key answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// Each key is what its name says: `read`, `research`, anything else the key of the operator.
    Usual,
    /// The key is refused.
    Refused,
    /// The key is good but may use no tool.
    Nothing,
    /// The check fails.
    Broken,
    /// Each key is what its name says, and has used up its requests.
    Spent,
}

struct Keys(Check);

#[async_trait]
impl CredentialProvider for Keys {
    async fn resolve(
        &self,
        parts: &Parts,
        _: &CredentialNeed,
    ) -> Result<Option<Principal>, Problem> {
        let sent = parts.headers.get(header::AUTHORIZATION);
        let sent = sent
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        let key = sent.strip_prefix("Bearer ").unwrap_or_default();
        let caller = match (self.0, key) {
            (Check::Refused, _) => return Err(Problem::unauthorized("Invalid API key.")),
            (Check::Broken, _) => return Err(Problem::unavailable("sign_in_unavailable", "Down.")),
            (Check::Nothing, _) => key_with(&[]),
            (Check::Usual | Check::Spent, "read") => key_with(&["read"]),
            (Check::Usual | Check::Spent, "research") => key_with(&["research"]),
            (Check::Usual | Check::Spent, _) => Caller::OperatorKey,
        };
        let [acme, _] = two_workspaces();
        Ok(Some(Principal {
            workspace: acme,
            caller,
        }))
    }

    /// The local owner is there. Anybody else has left the workspace.
    async fn resolve_run(&self, pass: &RunPass) -> Result<Principal, Problem> {
        let [acme, _] = two_workspaces();
        match pass.works_for() {
            RunFor::LocalOwner => Ok(pass.caller(acme, WorksFor::LocalOwner)),
            RunFor::Person(_) => Err(Problem::forbidden("not_a_member", "They left.")),
        }
    }
}

fn key_with(scopes: &[&'static str]) -> Caller {
    Caller::IntegrationKey {
        id: KeyId(Uuid::from_u128(7)),
        scopes: scopes
            .iter()
            .map(|scope| ScopeName::from_static(scope))
            .collect(),
    }
}

/// Research includes reading, as the keys of the product have it.
fn grants() -> Grants {
    let read = ScopeName::from_static("read");
    let scope = |name: &'static str, includes: Vec<ScopeName>| ScopeDecl {
        name: ScopeName::from_static(name),
        title: name.to_owned(),
        includes,
    };
    Grants::new(
        vec![scope("read", Vec::new()), scope("research", vec![read])],
        Vec::new(),
    )
}

/// A guard with the grants of the product. A key that has used up its requests made the one it may make.
fn guard(check: Check) -> Guard {
    let one = "1/60".parse().expect("limits");
    let classes = if check == Check::Spent {
        HashMap::from([(RateClass::Standard, one)])
    } else {
        HashMap::new()
    };
    let guard = Guard::new(GuardParts {
        provider: Arc::new(Keys(check)),
        grants: grants(),
        switches: Arc::new(AllOn),
        limits: RateLimits::new(classes, Arc::new(SystemClock)),
        origins: OtherOrigins::new(Vec::new()),
        demo: false,
        body_bytes: 1024,
    });
    if check == Check::Spent {
        let (parts, ()) = Request::new(()).into_parts();
        let [acme, _] = two_workspaces();
        for caller in [Caller::OperatorKey, key_with(&[])] {
            let principal = Principal {
                workspace: acme.clone(),
                caller,
            };
            guard
                .take(RateClass::Standard, &principal, &parts)
                .expect("the one request");
        }
    }
    guard
}

/// The folder of the recorded tools.
fn contracts() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../contracts/tools")
}

fn read_json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).expect("a recorded file");
    serde_json::from_str(&text).expect("JSON")
}

/// The names a key of each scope saw.
fn seen_by_keys() -> BTreeMap<String, BTreeSet<String>> {
    let visibility = read_json(&contracts().join("visibility.json"));
    let names = |scope: &str| -> BTreeSet<String> {
        let names = visibility[scope].as_array().expect("names");
        names
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    };
    BTreeMap::from([
        ("read".to_owned(), names("read")),
        ("research".to_owned(), names("research")),
    ])
}

/// The 243 tools of the record, each behind an operation of its own at `/v1/tools/<name>`.
pub fn recorded_tools() -> Vec<AgentTool> {
    let seen = seen_by_keys();
    let mut files: Vec<PathBuf> = std::fs::read_dir(contracts().join("schemas"))
        .expect("the recorded schemas")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|file| tool_of(&read_json(&file), &seen))
        .collect()
}

fn tool_of(entry: &Value, seen: &BTreeMap<String, BTreeSet<String>>) -> AgentTool {
    let name = entry["name"].as_str().expect("a name");
    let mark = |name: &str| entry["annotations"][name].as_bool();
    let hints = ToolHints {
        read_only: mark("readOnlyHint"),
        destructive: mark("destructiveHint"),
        idempotent: mark("idempotentHint"),
        open_world: mark("openWorldHint"),
    };
    let mut input = entry["inputSchema"].clone();
    input.as_object_mut().expect("an object").remove("$schema");
    let scope = ["read", "research"]
        .into_iter()
        .find(|scope| seen[*scope].contains(name));
    let method = if hints.read_only == Some(true) {
        Method::GET
    } else {
        Method::POST
    };
    AgentTool {
        note: ToolNote::new(ToolName::parse(name).expect("a tool name")),
        module: ModuleId::from_static("tools"),
        description: entry["description"].as_str().expect("a text").to_owned(),
        hints,
        input,
        places: BTreeMap::new(),
        access: AccessRule {
            integration_access: scope.map(ScopeName::from_static),
            ..AccessRule::signed_in()
        },
        operation: Some(ToolOperation {
            id: entry["operationId"].as_str().unwrap_or_default().to_owned(),
            method,
            path: format!("/v1/tools/{name}"),
            takes_body: false,
        }),
    }
}

/// The API answers every operation with what this function makes of the request.
pub type Answers = Arc<dyn Fn(Request<Body>) -> Response + Send + Sync>;

/// A tool server with these tools, these keys, this API and these trusted origins.
pub fn server(tools: Vec<AgentTool>, check: Check, api: Answers, origins: &[&str]) -> Router {
    tool_server(tools, check, api, origins).router()
}

/// The same tool server, before it is a router.
pub fn tool_server(
    tools: Vec<AgentTool>,
    check: Check,
    api: Answers,
    origins: &[&str],
) -> ToolServer {
    let api = Router::new().fallback(move |request: Request<Body>| {
        let api = api.clone();
        async move { api(request) }
    });
    ToolServer {
        api,
        tools,
        provider: Arc::new(Keys(check)),
        guard: guard(check),
        switches: Arc::new(AllOn),
        origins: origins.iter().map(|origin| (*origin).to_owned()).collect(),
    }
}

/// Sends one request, and gives back its answer.
pub async fn ask(server: &Router, request: Request<Body>) -> Response {
    server.clone().oneshot(request).await.expect("an answer")
}
