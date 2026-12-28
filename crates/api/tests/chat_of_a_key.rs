// SPDX-License-Identifier: Apache-2.0
//! An integration key in a conversation of its own, with the tools of this build: a yes of the key starts what the key
//! may start directly, and nothing else.
#![cfg(all(feature = "chat", feature = "toolbox", feature = "workspaces"))]
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use axum::body::{Body, to_bytes};
use axum::http::request::Parts;
use axum::http::{Request, StatusCode, header};
use axum::response::IntoResponse as _;
use axum::{Json, Router};
use ever_pinler_api::compose;
use ever_pinler_auth::{CredentialProvider, Grants, Guard, GuardParts};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::SystemClock;
use ever_pinler_core::id::KeyId;
use ever_pinler_core::name::ScopeName;
use ever_pinler_core::principal::{Caller, Principal};
use ever_pinler_core::problem::Problem;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_http::{AllOn, ApiResult, OtherOrigins, RateLimits};
use ever_pinler_mcp::ToolServer;
use ever_pinler_mod_chat::ChatModule;
use ever_pinler_model_api::{ChatReply, ModelChat, ToolCall};
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{
    AgentTool, AgentTools, AgentToolsSlot, Module as _, OfferedTool, ToolAnswer, tools_of,
};
use ever_pinler_plugin_model_fake::{FakeModel, Scripted};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Map, Value, json};
use uuid::Uuid;

const SOME_ID: &str = "0190f0a0-0000-7000-8000-000000000003";
const KEY: &str = "Bearer the-key-of-this-test";
/// How many tools a model may call at once.
const AT_ONCE: usize = 6;

/// What reached the API: the method, the path and the credential.
type Reached = Arc<Mutex<Vec<(String, String, String)>>>;

/// The tools ask nobody who calls: the chat tells them.
struct Nobody;

#[async_trait]
impl CredentialProvider for Nobody {
    async fn resolve(&self, _: &Parts, _: &CredentialNeed) -> Result<Option<Principal>, Problem> {
        Ok(None)
    }
}

/// The tools of this build, before an API that writes down what reaches it.
fn tool_server(reached: &Reached) -> ToolServer {
    let registry = compose();
    let modules = || registry.modules().iter();
    let grants = Grants::new(
        modules().flat_map(|module| module.scopes()).collect(),
        modules().flat_map(|module| module.permissions()).collect(),
    );
    let reached = reached.clone();
    let api = Router::new().fallback(move |request: Request<Body>| {
        let credential = request.headers().get(header::AUTHORIZATION);
        let credential = credential.and_then(|value| value.to_str().ok());
        let call = (
            request.method().to_string(),
            request.uri().path().to_owned(),
            credential.unwrap_or_default().to_owned(),
        );
        locked(&reached).push(call);
        async { Json(json!({})).into_response() }
    });
    ToolServer {
        api,
        tools: modules()
            .flat_map(|module| tools_of(module.as_ref()).0)
            .collect(),
        provider: Arc::new(Nobody),
        guard: Guard::new(GuardParts {
            provider: Arc::new(Nobody),
            grants,
            switches: Arc::new(AllOn),
            limits: RateLimits::new(HashMap::new(), Arc::new(SystemClock)),
            origins: OtherOrigins::new(Vec::new()),
            demo: false,
            body_bytes: 64 * 1024,
        }),
        switches: Arc::new(AllOn),
        origins: Vec::new(),
    }
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The tools of the server, offered as to somebody else. A call is always the one of the caller.
struct OfferedAsTo {
    somebody: Principal,
    tools: Arc<ToolServer>,
}

#[async_trait]
impl AgentTools for OfferedAsTo {
    async fn offered(&self, _: &Principal, sent: &Parts) -> ApiResult<Vec<OfferedTool>> {
        self.tools.offered(&self.somebody, sent).await
    }

    async fn call(
        &self,
        name: &str,
        input: Map<String, Value>,
        caller: &Principal,
        sent: &Parts,
    ) -> ToolAnswer {
        self.tools.call(name, input, caller, sent).await
    }
}

/// A key with the scope that may say yes in a conversation.
fn key() -> Principal {
    let [acme, _] = two_workspaces();
    Principal {
        workspace: acme,
        caller: Caller::IntegrationKey {
            id: KeyId(Uuid::from_u128(7)),
            scopes: std::iter::once(ScopeName::from_static("research")).collect(),
        },
    }
}

struct Chat {
    _database: TestDatabase,
    host: TestHost,
    model: FakeModel,
}

impl Chat {
    async fn new() -> Self {
        let database = TestDatabase::migrated(ChatModule.migrations()).await;
        let model = FakeModel::default();
        let host = TestHost::new(database.app().await);
        Self {
            host: host.offer::<dyn ModelChat>(Arc::new(model.clone())),
            _database: database,
            model,
        }
    }

    /// One request of the key, with these tools on it.
    async fn post(&self, tools: &Arc<dyn AgentTools>, path: &str, body: &Value) -> Value {
        let slot = AgentToolsSlot::default();
        slot.fill(tools);
        let request = Request::post(path)
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, KEY)
            .extension(slot)
            .body(Body::from(body.to_string()))
            .expect("a request");
        let answer = self.host.send(&ChatModule, Some(&key()), request).await;
        let status = answer.status();
        let body = to_bytes(answer.into_body(), usize::MAX).await;
        let body: Value = serde_json::from_slice(&body.expect("a body")).expect("JSON");
        assert!(
            [StatusCode::OK, StatusCode::CREATED].contains(&status),
            "{path}: {body}"
        );
        body
    }

    /// The steps of a conversation in which the model called these tools at once.
    async fn calling(
        &self,
        tools: &Arc<dyn AgentTools>,
        called: &[&AgentTool],
    ) -> (String, Vec<Value>) {
        let tool_calls = called.iter().map(|tool| ToolCall {
            id: format!("call-{}", tool.note.name),
            name: tool.note.name.to_string(),
            input: input_of(tool),
        });
        let calls = ChatReply {
            tool_calls: tool_calls.collect(),
            ..ChatReply::text("")
        };
        self.model.answer(Scripted::reply(calls)).expect("calls");
        let words = Scripted::reply(ChatReply::text("That is how it stands."));
        self.model.then(words).expect("words");
        let chat = self.post(tools, "/v1/chats", &json!({})).await;
        let chat = chat["id"].as_str().expect("an id").to_owned();
        let asked = json!({ "text": "Please go ahead." });
        let turn = self
            .post(tools, &format!("/v1/chats/{chat}/messages"), &asked)
            .await;
        let steps = steps_of(&turn);
        assert_eq!(steps.len(), called.len(), "{turn}");
        (chat, steps)
    }

    /// The step after the key said yes to it.
    async fn yes(&self, tools: &Arc<dyn AgentTools>, chat: &str, step: &Value) -> Value {
        let id = step["id"].as_str().expect("an id");
        let path = format!("/v1/chats/{chat}/steps/{id}");
        let turn = self.post(tools, &path, &json!({ "run": true })).await;
        let after = steps_of(&turn).into_iter().find(|one| one["id"] == id);
        after.expect("the step")
    }
}

/// The steps of the last message.
fn steps_of(turn: &Value) -> Vec<Value> {
    let answer = turn["messages"].as_array().and_then(|all| all.last());
    let parts = answer.expect("an answer")["parts"].as_array();
    let steps = parts.expect("parts").iter();
    steps
        .filter(|part| part["kind"] == "step")
        .cloned()
        .collect()
}

/// An id at every place of the address.
fn input_of(tool: &AgentTool) -> Value {
    let places = tool.places.iter();
    let in_address = places.filter(|(_, member)| member.as_str().starts_with("path."));
    let input = in_address.map(|(name, _)| (name.clone(), json!(SOME_ID)));
    Value::Object(input.collect())
}

/// Whether this path is one of the operation behind the tool.
fn is_of(tool: &AgentTool, (method, path): (&str, &str)) -> bool {
    let operation = tool.operation.as_ref().expect("an operation");
    let (mut asked, mut own) = (path.split('/'), operation.path.split('/'));
    let same = own.by_ref().all(|part| {
        let given = asked.next();
        given == Some(part) || (given.is_some() && part.starts_with('{'))
    });
    same && asked.next().is_none() && operation.method.as_str() == method
}

#[tokio::test]
async fn a_key_starts_nothing_through_its_own_chat_that_it_may_not_start_directly() {
    let reached = Reached::default();
    let server = Arc::new(tool_server(&reached));
    let as_the_key: Arc<dyn AgentTools> = server.clone();
    let [acme, _] = two_workspaces();
    // As if the list had been longer than what the key may do: only then does such a step wait for a yes at all.
    let too_long: Arc<dyn AgentTools> = Arc::new(OfferedAsTo {
        somebody: operator_of(&acme),
        tools: server.clone(),
    });
    let (sent, ()) = Request::new(()).into_parts();
    let names = async |tools: &Arc<dyn AgentTools>| {
        let offered = tools.offered(&key(), &sent).await.expect("the tools");
        // A step with a decision shows a record first, which the tests of the chat hold.
        let waits = offered.into_iter().filter(|tool| {
            tool.asks_first() && tool.decision.is_none() && tool.module.as_str() != "chat"
        });
        waits.map(|tool| tool.name).collect::<BTreeSet<_>>()
    };
    let (own, all) = (names(&as_the_key).await, names(&too_long).await);
    let waiting = server.tools.iter().filter(|tool| {
        let runs_here = tool.operation.is_some() && tool.note.handler.is_none();
        runs_here && all.contains(tool.note.name.as_str())
    });
    let (open, closed): (Vec<&AgentTool>, Vec<&AgentTool>) =
        waiting.partition(|tool| own.contains(tool.note.name.as_str()));
    assert!(!open.is_empty() && !closed.is_empty(), "{own:?} {all:?}");

    let chat = Chat::new().await;
    for called in closed.chunks(AT_ONCE) {
        let (_, steps) = chat.calling(&as_the_key, called).await;
        for step in steps {
            assert_eq!(step["state"], "failed", "nobody is asked: {step}");
        }
    }
    assert_eq!(*locked(&reached), Vec::new(), "nothing was started");

    for at_the_yes in [&too_long, &as_the_key] {
        for called in closed.chunks(AT_ONCE) {
            let (id, steps) = chat.calling(&too_long, called).await;
            locked(&reached).clear();
            for step in steps {
                assert_eq!(step["state"], "waiting", "{step}");
                let after = chat.yes(at_the_yes, &id, &step).await;
                assert_eq!(after["state"], "failed", "{after}");
                let why = after["result"].as_str().expect("a reason");
                assert!(why.ends_with(" disabled"), "{why}");
            }
            assert_eq!(
                *locked(&reached),
                Vec::new(),
                "a yes of the key started something"
            );
        }
    }

    for called in open.chunks(AT_ONCE) {
        let (id, steps) = chat.calling(&as_the_key, called).await;
        for (tool, step) in called.iter().zip(steps) {
            assert_eq!(step["state"], "waiting", "{step}");
            locked(&reached).clear();
            chat.yes(&as_the_key, &id, &step).await;
            let calls = locked(&reached).clone();
            assert_eq!(calls.len(), 1, "{}: {calls:?}", tool.note.name);
            let (method, path, credential) = calls.first().expect("the call");
            assert!(is_of(tool, (method, path)), "{method} {path}");
            assert_eq!(credential, KEY, "the operation asks the key itself again");
        }
    }
}
