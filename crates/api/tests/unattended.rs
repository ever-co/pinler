// SPDX-License-Identifier: Apache-2.0
//! What a run of an assistant may use while nobody sits there, against every operation of this build: the list keeps the
//! rules its head promises, and a run of an owner that names every tool there is gets the ones on the list and no other.
#![cfg(feature = "full")]
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use axum::routing::any;
use ever_pinler_api::{compose, document};
use ever_pinler_auth::{Grants, Guard, GuardParts, LocalOwner};
use ever_pinler_core::access::{Audience, CredentialNeed};
use ever_pinler_core::clock::SystemClock;
use ever_pinler_core::id::AssistantRunId;
use ever_pinler_core::name::ToolName;
use ever_pinler_http::{
    AllOn, OUTSIDE_ITS_LIST, Operation, Operations, OtherOrigins, RateLimits, RunFor, RunPass,
    StepOfRun, unattended_tools,
};
use ever_pinler_module_api::{AgentTool, tools_of};
use ever_pinler_plugin_api::tool::ToolPolicy;
use ever_pinler_test_utils::two_workspaces;
use serde_json::Value;
use tower::ServiceExt as _;
use uuid::Uuid;

/// The project of the run.
const PROJECT: Uuid = Uuid::from_u128(0x5173);
/// The parts that hold keys, members, sign-in and models, and the chat, where a run would talk to itself.
const NEVER: [&str; 5] = ["chat", "connections", "identity", "platform", "workspaces"];

/// Every tool of this build, by its name.
fn tools() -> BTreeMap<String, AgentTool> {
    let registry = compose();
    let tools = registry.modules().iter().flat_map(|module| {
        let (tools, problems) = tools_of(module.as_ref());
        assert_eq!(problems, Vec::<String>::new());
        tools
    });
    tools
        .map(|tool| (tool.note.name.to_string(), tool))
        .collect()
}

/// Every operation of this build, and what a scope and a role of it mean.
fn operations() -> (Operations, Grants) {
    let registry = compose();
    let modules = || registry.modules().iter();
    let build = document(modules().map(AsRef::as_ref)).expect("a document");
    let grants = Grants::new(
        modules().flat_map(|module| module.scopes()).collect(),
        modules().flat_map(|module| module.permissions()).collect(),
    );
    (Operations::of(&build, None), grants)
}

fn tool_of(operation: &Operation) -> Option<&ToolName> {
    match &operation.policy.tool {
        ToolPolicy::Tool(note) => Some(&note.name),
        ToolPolicy::Exempt { .. } => None,
    }
}

/// An address of the operation: the first value is the project of the run, the others are one record.
fn address_of(operation: &Operation) -> String {
    let own = PROJECT.to_string();
    let record = Uuid::from_u128(0x7E).to_string();
    let mut values = std::iter::once(own).chain(std::iter::repeat(record));
    let parts = operation.path.split('/').map(|part| {
        if part.starts_with('{') {
            values.next().unwrap_or_default()
        } else {
            part.to_owned()
        }
    });
    parts.collect::<Vec<_>>().join("/")
}

#[test]
fn every_tool_on_the_list_keeps_the_rules_of_its_head() {
    let tools = tools();
    for name in unattended_tools() {
        let tool = tools.get(name).expect(name);
        let operation = tool.operation.as_ref().expect(name);
        let in_project = operation.path.starts_with("/v1/projects/{");
        assert!(in_project, "{name}: {}", operation.path);
        let module = tool.module.as_str();
        assert!(!NEVER.contains(&module), "{name} belongs to {module}");
        assert_eq!(tool.access.audience, Audience::Members, "{name}");
        assert_eq!(tool.access.credential, CredentialNeed::Required, "{name}");
        let decides = tool.access.page_of_a_person().is_some() || tool.note.decision.is_some();
        assert!(!decides, "{name} decides something for a person");
        assert!(tool.note.handler.is_none(), "{name} has no operation");
        let only_reads = tool.hints.read_only == Some(true);
        let goes_back = tool.note.undone_by.is_some();
        assert!(
            only_reads || goes_back,
            "{name} changes something, and its note names no way back"
        );
    }
}

/// The run works for the owner of the installation, who may do everything, and its step names every tool there is.
#[tokio::test]
async fn a_run_of_an_owner_gets_the_tools_on_the_list_and_nothing_else_of_this_build() {
    let (operations, grants) = operations();
    let [workspace, _] = two_workspaces();
    let pass = RunPass::issue(StepOfRun {
        workspace: workspace.id,
        project: PROJECT,
        assistant: None,
        run: AssistantRunId(Uuid::from_u128(3)),
        step: 1,
        works_for: RunFor::LocalOwner,
        tools: tools().into_values().map(|tool| tool.note.name).collect(),
    });
    let all: Vec<Arc<Operation>> = operations.iter().cloned().collect();
    let paths: BTreeSet<&str> = all.iter().map(|one| one.path.as_str()).collect();
    let api = paths.into_iter().fold(Router::new(), |api, path| {
        api.route(path, any(|| async { "it ran" }))
    });
    let guard = Guard::new(GuardParts {
        provider: Arc::new(LocalOwner::new(workspace, Arc::new(SystemClock))),
        grants,
        switches: Arc::new(AllOn),
        limits: RateLimits::new(HashMap::new(), Arc::new(SystemClock)),
        origins: OtherOrigins::new(Vec::new()),
        demo: false,
        body_bytes: 64 * 1024,
    });
    let api = guard.around(api, operations);

    let mut ran = BTreeSet::new();
    let mut closed = BTreeSet::new();
    for operation in &all {
        let request = Request::builder()
            .method(operation.method.clone())
            .uri(address_of(operation))
            .extension(pass.clone())
            .body(Body::empty())
            .expect("a request");
        let answer = api.clone().oneshot(request).await.expect("an answer");
        let status = answer.status();
        let body = to_bytes(answer.into_body(), usize::MAX).await;
        let body = body.expect("a body");
        let id = &operation.id;
        if status == StatusCode::OK {
            let tool = tool_of(operation).expect(id);
            ran.insert(tool.to_string());
            continue;
        }
        let refused: Value = serde_json::from_slice(&body).expect(id);
        assert_eq!(
            (status.as_u16(), &refused["code"]),
            (403, &OUTSIDE_ITS_LIST.into()),
            "{id}"
        );
        closed.insert(id.clone());
    }
    let list: BTreeSet<String> = unattended_tools().map(str::to_owned).collect();
    assert_eq!(ran, list);
    // Some of what must never be open, by name, so that a mistake in the walk above does not go unseen.
    for id in [
        "approvePitch",
        "changeWorkspaceMemberRole",
        "decideChatStep",
        "issueAccountIntegrationKey",
        "saveModelChoices",
        "setToolConnection",
        "signInPassword",
    ] {
        assert!(closed.contains(id), "{id}");
    }
}
