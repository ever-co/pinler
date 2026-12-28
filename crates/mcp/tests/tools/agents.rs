// SPDX-License-Identifier: Apache-2.0
//! The tools as a module of the same process uses them for a model, such as the chat: the list a caller may use, and
//! calls that go to the API with the session of the request that asks.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, PoisonError};

use axum::body::Body;
use axum::http::request::Parts;
use axum::http::{HeaderValue, Request, StatusCode, header};
use axum::response::{IntoResponse as _, Response};
use ever_pinler_core::id::{AssistantRunId, PersonId};
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::{Caller, Person, Principal, Role, WorksFor};
use ever_pinler_http::{
    AppAddress, FromBrowser, RunFor, RunPass, StepOfRun, ThroughTool, outside_its_list,
};
use ever_pinler_module_api::{AgentTool, AgentTools as _};
use ever_pinler_plugin_api::tool::Member;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::world::{Answers, Check, recorded_tools, tool_server};

/// What the API saw of a request.
#[derive(Debug, Clone, Default)]
struct Seen {
    browser: Option<FromBrowser>,
    tool: Option<ThroughTool>,
    cookie: Option<HeaderValue>,
    workspace: Option<HeaderValue>,
    credential: Option<HeaderValue>,
    pass: Option<RunPass>,
    path: String,
}

/// An API that answers every request with one object and keeps what it saw of the last one.
fn watching_api() -> (Answers, Arc<Mutex<Seen>>) {
    let seen = Arc::new(Mutex::new(Seen::default()));
    let kept = Arc::clone(&seen);
    let api: Answers = Arc::new(move |request: Request<Body>| -> Response {
        let saw = Seen {
            browser: request.extensions().get::<FromBrowser>().copied(),
            tool: request.extensions().get::<ThroughTool>().copied(),
            cookie: request.headers().get(header::COOKIE).cloned(),
            workspace: request.headers().get("x-pinler-workspace").cloned(),
            credential: request.headers().get(header::AUTHORIZATION).cloned(),
            pass: request.extensions().get::<RunPass>().cloned(),
            path: request.uri().path().to_owned(),
        };
        *kept.lock().unwrap_or_else(PoisonError::into_inner) = saw;
        (StatusCode::OK, axum::Json(json!({ "id": "a" }))).into_response()
    });
    (api, seen)
}

/// A request of a page of the app, as the web door passes it on.
fn from_page() -> Parts {
    let request = Request::builder()
        .header(header::COOKIE, "pinler_session=made-up")
        .header("x-pinler-workspace", "acme")
        .body(())
        .expect("a request");
    let (mut parts, ()) = request.into_parts();
    FromBrowser::mark(&mut parts, &AppAddress(None));
    parts
}

/// A request of a program with its key.
fn from_program() -> Parts {
    let request = Request::builder()
        .header(header::AUTHORIZATION, "Bearer research")
        .header("x-pinler-workspace", "acme")
        .body(())
        .expect("a request");
    request.into_parts().0
}

fn reading_tool(tools: &[AgentTool]) -> String {
    let reads = tools.iter().find(|tool| tool.hints.read_only == Some(true));
    let reads = reads.expect("a tool that reads");
    reads.note.name.as_str().to_owned()
}

#[tokio::test]
async fn a_call_for_a_page_carries_the_session_of_its_browser() {
    let (api, seen) = watching_api();
    let tools = recorded_tools();
    let name = reading_tool(&tools);
    let server = tool_server(tools, Check::Usual, api, &[]);
    let caller = operator_of(&two_workspaces()[0]);
    let answer = server.call(&name, Map::new(), &caller, &from_page()).await;
    assert!(!answer.failed, "{}", answer.text);
    assert_eq!(answer.value, Some(json!({ "id": "a" })));
    let seen = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert!(seen.browser.is_some(), "the API knows a browser asked");
    assert!(seen.tool.is_some(), "and that a model chose the call");
    let cookie = seen.cookie.expect("the cookie of the session");
    assert_eq!(cookie, "pinler_session=made-up");
    assert!(
        seen.workspace.is_none(),
        "a browser names no workspace in a header"
    );
}

#[tokio::test]
async fn a_call_for_a_program_names_its_workspace_and_no_browser() {
    let (api, seen) = watching_api();
    let tools = recorded_tools();
    let name = reading_tool(&tools);
    let server = tool_server(tools, Check::Usual, api, &[]);
    let caller = operator_of(&two_workspaces()[0]);
    let answer = server
        .call(&name, Map::new(), &caller, &from_program())
        .await;
    assert!(!answer.failed, "{}", answer.text);
    let seen = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert!(seen.browser.is_none());
    assert!(seen.tool.is_some());
    assert_eq!(seen.workspace.expect("the workspace"), "acme");
}

/// The guard reads the credential of a request and not who somebody says calls. An assistant that came with the session of
/// a person would be that person, and could give their yes.
#[tokio::test]
async fn an_assistant_calls_nothing_with_the_session_of_a_person() {
    let (api, seen) = watching_api();
    let tools = recorded_tools();
    let name = reading_tool(&tools);
    let server = tool_server(tools, Check::Usual, api, &[]);
    let mut caller = operator_of(&two_workspaces()[0]);
    caller.caller = Caller::Assistant {
        assistant: None,
        run: AssistantRunId(Uuid::from_u128(2)),
        works_for: WorksFor::LocalOwner,
    };
    for sent in [from_page(), from_program()] {
        let answer = server.call(&name, Map::new(), &caller, &sent).await;
        assert_eq!(
            (answer.failed, answer.text),
            (true, outside_its_list().message)
        );
    }
    let saw = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(saw.path, "", "nothing reached the API");
}

#[tokio::test]
async fn a_page_is_offered_only_the_tools_a_page_may_call() {
    let (api, _) = watching_api();
    let mut tools = recorded_tools();
    let name = reading_tool(&tools);
    for tool in &mut tools {
        tool.access.browser = tool.note.name.as_str() == name;
    }
    let server = tool_server(tools, Check::Usual, api, &[]);
    let caller = operator_of(&two_workspaces()[0]);
    let for_page = server
        .offered(&caller, &from_page())
        .await
        .expect("the tools");
    let names: Vec<&str> = for_page.iter().map(|tool| tool.name.as_str()).collect();
    assert_eq!(names, [name.as_str()]);
    let for_program = server
        .offered(&caller, &from_program())
        .await
        .expect("the tools");
    assert!(for_program.len() > 1);
}

#[tokio::test]
async fn an_assistant_is_offered_what_whom_it_works_for_may_call() {
    let (api, _) = watching_api();
    let server = tool_server(recorded_tools(), Check::Usual, api, &[]);
    let [acme, _] = two_workspaces();
    let offered_to = async |caller: Caller| {
        let caller = Principal {
            workspace: acme.clone(),
            caller,
        };
        let offered = server.offered(&caller, &from_program()).await;
        let names = offered.expect("the tools").into_iter();
        names.map(|tool| tool.name).collect::<BTreeSet<_>>()
    };
    let person = |role| Person {
        id: PersonId(Uuid::from_u128(1)),
        own_workspace: acme.id,
        role,
    };
    let assistant_of = |works_for| Caller::Assistant {
        assistant: None,
        run: AssistantRunId(Uuid::from_u128(2)),
        works_for,
    };
    let mut counts = Vec::new();
    for role in [Role::Viewer, Role::Editor, Role::Owner] {
        let themselves = offered_to(Caller::Account(person(role))).await;
        let assistant = offered_to(assistant_of(WorksFor::Account(person(role)))).await;
        assert_eq!(assistant, themselves, "{role:?}");
        counts.push(assistant.len());
    }
    assert!(counts[0] > 0 && counts[0] < counts[1], "{counts:?}");
    let local = offered_to(assistant_of(WorksFor::LocalOwner)).await;
    assert_eq!(Some(&local.len()), counts.last());
}

/// The recorded tools with one in a project: `list_runs`, at the address it has.
fn tools_with_a_project() -> Vec<AgentTool> {
    let mut tools = recorded_tools();
    let runs = tools
        .iter_mut()
        .find(|tool| tool.note.name.as_str() == "list_runs");
    let runs = runs.expect("the tool");
    let operation = runs.operation.as_mut().expect("an operation");
    "/v1/projects/{id}/runs".clone_into(&mut operation.path);
    runs.places = [("projectId".to_owned(), Member::path("id"))].into();
    tools
}

/// The project of the run.
const OWN: Uuid = Uuid::from_u128(5);

fn pass(works_for: RunFor, tools: &[&'static str]) -> RunPass {
    let tools = tools.iter().map(|name| ToolName::from_static(name));
    RunPass::issue(StepOfRun {
        workspace: two_workspaces()[0].id,
        project: OWN,
        assistant: None,
        run: AssistantRunId(Uuid::from_u128(2)),
        step: 1,
        works_for,
        tools: tools.collect(),
    })
}

#[tokio::test]
async fn a_run_is_offered_the_tools_of_its_step() {
    let (api, _) = watching_api();
    let server = tool_server(tools_with_a_project(), Check::Usual, api, &[]);
    let of_step = ["get_report", "list_runs", "create_project"];
    let offered = server
        .offered_to_run(&pass(RunFor::LocalOwner, &of_step))
        .await;
    let offered = offered.expect("the tools").into_iter();
    let names: Vec<String> = offered.map(|tool| tool.name).collect();
    assert_eq!(
        names,
        ["get_report", "list_runs"],
        "making a project is not for runs"
    );
    let left = RunFor::Person(PersonId(Uuid::from_u128(1)));
    let refused = server.offered_to_run(&pass(left, &of_step)).await;
    assert_eq!(refused.expect_err("nobody is there").problem.status, 403);
}

#[tokio::test]
async fn a_call_of_a_run_carries_its_pass_and_no_credential() {
    let (api, seen) = watching_api();
    let server = tool_server(tools_with_a_project(), Check::Usual, api, &[]);
    let pass = pass(RunFor::LocalOwner, &["list_runs"]);
    let answer = server.call_in_run("list_runs", Map::new(), &pass).await;
    assert!(!answer.failed, "{}", answer.text);
    let saw = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(saw.path, format!("/v1/projects/{OWN}/runs"));
    assert_eq!(saw.pass.expect("the pass").run(), pass.run());
    assert!(saw.tool.is_some(), "a model chose the call");
    assert!(saw.browser.is_none() && saw.cookie.is_none());
    assert!(saw.credential.is_none() && saw.workspace.is_none());

    // The guard answers for a project the model named itself.
    let other = Uuid::from_u128(6);
    let input = Map::from_iter([("projectId".to_owned(), Value::String(other.to_string()))]);
    server.call_in_run("list_runs", input, &pass).await;
    let saw = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(saw.path, format!("/v1/projects/{other}/runs"));
}

#[tokio::test]
async fn a_run_calls_nothing_outside_its_step_and_nothing_for_somebody_who_left() {
    let (api, seen) = watching_api();
    let server = tool_server(tools_with_a_project(), Check::Usual, api, &[]);
    let there = pass(RunFor::LocalOwner, &["get_report", "create_project"]);
    for closed in ["list_runs", "create_project", "no_such_tool"] {
        let answer = server.call_in_run(closed, Map::new(), &there).await;
        assert!(answer.failed);
        assert_eq!(answer.text, outside_its_list().message, "{closed}");
    }
    let left = RunFor::Person(PersonId(Uuid::from_u128(1)));
    let answer = server
        .call_in_run("list_runs", Map::new(), &pass(left, &["list_runs"]))
        .await;
    assert_eq!((answer.failed, answer.text.as_str()), (true, "They left."));
    let saw = seen.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(saw.path, "", "nothing reached the API");
}
