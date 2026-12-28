// SPDX-License-Identifier: Apache-2.0
//! A call: from the flat input to a request of the API in the same process, and from its answer to the result an agent
//! reads.

use std::time::{Duration, Instant};

use axum::body::{Body, to_bytes};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Request, header};
use axum::response::Response;
use ever_pinler_core::principal::Principal;
use ever_pinler_http::{ClientAddress, FromBrowser, RunPass, ThroughTool, outside_its_list};
use ever_pinler_module_api::{AgentTool, HEADERS_OF_THE_SERVER, ToolOperation};
use ever_pinler_plugin_api::tool::{Member, TOOL_WAIT_SECONDS, ToolBody};
use serde_json::{Map, Value, json};
use tower::ServiceExt as _;
use tracing::{Instrument as _, Span};

use crate::ToolServer;
use crate::answer::failure;
use crate::refusal::{OutOfTime, read};

impl ToolServer {
    /// Calls a tool by its name. Every failure is a result an agent reads, never a failed request. One line of the log
    /// names the tool, the kind of caller, whether it failed and how long it took, never an input; the operation it
    /// called writes its own line under the same request number.
    pub(crate) async fn call(
        &self,
        name: &str,
        input: Map<String, Value>,
        (caller, sent): (&Principal, &Parts),
    ) -> Value {
        self.call_for(name, input, (caller, sent), Sender::Agent)
            .await
    }

    /// Calls a tool for one who sent `sent`: an agent of the tool server, or a request of the API, whose session goes on
    /// to the call.
    pub(crate) async fn call_for(
        &self,
        name: &str,
        input: Map<String, Value>,
        (caller, sent): (&Principal, &Parts),
        sender: Sender,
    ) -> Value {
        let started = Instant::now();
        let result = self.result(name, &input, (caller, sent), sender).await;
        let failed = result.get("isError") == Some(&Value::Bool(true));
        let ms = started.elapsed().as_millis();
        let caller = caller.kind();
        tracing::info!(tool = name, ?caller, failed, ms, "a tool answered");
        result
    }

    /// Calls a tool in a run. The guard decides at the call; here a tool outside the pass is refused before anything is
    /// read, and the project of the run stands in for one the model did not name. One it named goes on as it is, so the
    /// guard answers for it.
    pub(crate) async fn call_with(
        &self,
        name: &str,
        mut input: Map<String, Value>,
        pass: &RunPass,
    ) -> Value {
        let tool = self.tools.iter().find(|tool| {
            let is_it = tool.note.name.as_str() == name;
            is_it && pass.opens(&tool.note.name)
        });
        let Some(tool) = tool else {
            return failure(&outside_its_list().message);
        };
        if let Some(project) = input_of_project(tool) {
            let own = || Value::String(pass.project().to_string());
            input.entry(project.to_owned()).or_insert_with(own);
        }
        let caller = match self.provider.resolve_run(pass).await {
            Ok(caller) => caller,
            Err(refused) => return failure(&refused.message),
        };
        let (mut sent, ()) = Request::new(()).into_parts();
        sent.extensions.insert(pass.clone());
        self.call_for(name, input, (&caller, &sent), Sender::Run)
            .await
    }

    /// A tool of a module that is off is called all the same, so the agent reads the sentence of the API.
    async fn result(
        &self,
        name: &str,
        input: &Map<String, Value>,
        (caller, sent): (&Principal, &Parts),
        sender: Sender,
    ) -> Value {
        let Some(tool) = self
            .tools
            .iter()
            .find(|tool| tool.note.name.as_str() == name)
        else {
            return failure(&format!("MCP error -32602: Tool {name} not found"));
        };
        if !self.may_use(tool, caller) {
            return failure(&format!("MCP error -32602: Tool {name} disabled"));
        }
        let Some(operation) = tool
            .operation
            .as_ref()
            .filter(|_| tool.note.handler.is_none())
        else {
            let words = format!(
                "The tool {name} runs code of its module, which this server does not run yet."
            );
            return failure(&words);
        };
        let request = match request(tool, operation, input, sent) {
            Ok(request) => match sender {
                Sender::Agent => request,
                Sender::Api => with_session(request, sent),
                Sender::Run => with_pass(request, sent),
            },
            Err(wrong) => return failure(&wrong),
        };
        match self.send(request, wait_of(tool)).await {
            Ok(answer) => read(tool.note.refusal, answer).await,
            Err(OutOfTime) => failure("The operation was aborted due to timeout"),
        }
    }

    /// Runs the request as a task of its own, in the span of the request of the agent: past the wait the agent gets its
    /// answer, and the operation still ends.
    async fn send(&self, request: Request<Body>, wait: Duration) -> Result<Response, OutOfTime> {
        let api = self.api.clone();
        let call = async move { api.oneshot(request).await };
        let running = tokio::spawn(call.instrument(Span::current()));
        match tokio::time::timeout(wait, running).await {
            Ok(Ok(Ok(answer))) => Ok(answer),
            Ok(Ok(Err(never))) => match never {},
            Ok(Err(stopped)) => {
                tracing::error!(error = %stopped, "a call of a tool stopped");
                Ok(crate::refusal::stopped())
            }
            Err(_) => Err(OutOfTime),
        }
    }
}

/// Who a call stands in for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sender {
    /// An agent of the tool server, with its own credential.
    Agent,
    /// A request of the API, such as a message to the chat: the session of its browser, or the workspace a program
    /// chose, goes on to the call, so the person keeps their own rights.
    Api,
    /// A run of an assistant, with its pass and no credential.
    Run,
}

/// The pass of a run goes on as it is. Nothing else says who calls.
fn with_pass(mut request: Request<Body>, sent: &Parts) -> Request<Body> {
    if let Some(pass) = sent.extensions.get::<RunPass>() {
        request.extensions_mut().insert(pass.clone());
    }
    request
}

/// The input that names the project in the address of a tool, for one that works inside a project.
fn input_of_project(tool: &AgentTool) -> Option<&str> {
    let path = &tool.operation.as_ref()?.path;
    let place = path.strip_prefix("/v1/projects/")?.split('/').next()?;
    let place = place.strip_prefix('{')?.strip_suffix('}')?;
    let member = Member::path(place);
    let input = tool.places.iter().find(|(_, one)| **one == member);
    input.map(|(name, _)| name.as_str())
}

/// The cookies of a browser go on with its mark, so the guard reads the session as it read it for the request.
fn with_session(mut request: Request<Body>, sent: &Parts) -> Request<Body> {
    if let Some(browser) = sent.extensions.get::<FromBrowser>() {
        request.extensions_mut().insert(*browser);
        for cookies in sent.headers.get_all(header::COOKIE) {
            request
                .headers_mut()
                .append(header::COOKIE, cookies.clone());
        }
    }
    if let Some(workspace) = sent.headers.get(WORKSPACE) {
        request.headers_mut().insert(WORKSPACE, workspace.clone());
    }
    request
}

/// The workspace a program chose.
const WORKSPACE: HeaderName = HeaderName::from_static("x-pinler-workspace");

fn wait_of(tool: &AgentTool) -> Duration {
    let seconds = tool.note.wait_seconds.unwrap_or(TOOL_WAIT_SECONDS);
    Duration::from_secs(seconds.into())
}

/// The values of a request, each in its place.
#[derive(Debug, Default)]
struct Placed {
    path: Vec<(String, String)>,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    members: Map<String, Value>,
    whole: Option<Value>,
}

impl Placed {
    fn put(&mut self, member: &str, value: Value) {
        let (place, name) = member.split_once('.').unwrap_or((member, ""));
        let name = name.to_owned();
        match place {
            "path" => self.path.push((name, text(&value))),
            // An operation reads a list from its name standing there once for each entry.
            "query" => match &value {
                Value::Array(entries) => {
                    let each = entries.iter().map(|entry| (name.clone(), text(entry)));
                    self.query.extend(each);
                }
                one => self.query.push((name, text(one))),
            },
            "header" => self.headers.push((name, text(&value))),
            _ if name.is_empty() => self.whole = Some(value),
            _ => {
                self.members.insert(name, value);
            }
        }
    }
}

/// Takes the spaces around the texts at this path away. `words[]` means every text of a list, `checks[].name` the name of
/// every entry.
fn trim(value: &mut Value, path: &str) {
    if let Some(rest) = path.strip_prefix("[]") {
        let entries = value.as_array_mut().into_iter().flatten();
        entries.for_each(|entry| trim(entry, rest));
        return;
    }
    let path = path.strip_prefix('.').unwrap_or(path);
    if path.is_empty() {
        if let Value::String(words) = value {
            *words = words.trim().to_owned();
        }
        return;
    }
    let (member, rest) = path.split_at(path.find(['.', '[']).unwrap_or(path.len()));
    if let Some(value) = value.get_mut(member) {
        trim(value, rest);
    }
}

/// Puts the input where its note says, with the constants and the defaults of the note.
fn placed(tool: &AgentTool, input: &Map<String, Value>) -> Placed {
    let map = &tool.note.input;
    let mut placed = Placed::default();
    let mut input = Value::Object(input.clone());
    for path in &map.trim {
        trim(&mut input, path);
    }
    for (name, member) in &tool.places {
        let value = input.get_mut(name).map(Value::take);
        if let Some(value) = value.or_else(|| map.default.get(name).cloned()) {
            placed.put(member.as_str(), value);
        }
    }
    for (member, value) in &map.constant {
        placed.put(member.as_str(), value.clone());
    }
    placed
}

/// The request of a call, or the sentence an agent reads when the input cannot make one.
fn request(
    tool: &AgentTool,
    operation: &ToolOperation,
    input: &Map<String, Value>,
    sent: &Parts,
) -> Result<Request<Body>, String> {
    let name = &tool.note.name;
    let wrong = |what: String| {
        format!(
            "MCP error -32602: Input validation error: Invalid arguments for tool {name}: {what}"
        )
    };
    let placed = placed(tool, input);
    let mut address = operation.path.clone();
    for (place, value) in &placed.path {
        if matches!(value.as_str(), "" | "." | "..") {
            return Err(wrong(format!(
                "{} cannot stand in a path",
                input_name(tool, place)
            )));
        }
        let value = percent_encoding::utf8_percent_encode(value, PATH_VALUE).to_string();
        address = address.replace(&format!("{{{place}}}"), &value);
    }
    if let Some(missing) = still_named(&address) {
        return Err(wrong(format!("{} is required", input_name(tool, missing))));
    }
    if !placed.query.is_empty() {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.extend_pairs(&placed.query);
        address = format!("{address}?{}", query.finish());
    }
    let uri = address
        .parse()
        .map_err(|_| wrong("the address cannot be written".to_owned()))?;
    let mut request = Request::new(body(tool, operation, placed.whole, placed.members));
    *request.method_mut() = operation.method.clone();
    *request.uri_mut() = uri;
    request.extensions_mut().insert(ThroughTool);
    if let Some(address) = sent.extensions.get::<ClientAddress>() {
        request.extensions_mut().insert(*address);
    }
    write_headers(request.headers_mut(), placed.headers, &sent.headers);
    Ok(request)
}

/// The inputs a note puts in headers, then what the server writes itself: the kind of the body, the number of the
/// request of the agent, and the credential last, so no input can stand in for it.
fn write_headers(headers: &mut HeaderMap, inputs: Vec<(String, String)>, sent: &HeaderMap) {
    for (name, value) in inputs {
        let name = HeaderName::try_from(name);
        let value = HeaderValue::try_from(value);
        if let (Ok(name), Ok(value)) = (name, value)
            && !HEADERS_OF_THE_SERVER.contains(&name.as_str())
        {
            headers.insert(name, value);
        }
    }
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    if let Some(id) = sent.get(REQUEST_ID) {
        headers.insert(REQUEST_ID, id.clone());
    }
    if let Some(credential) = sent.get(header::AUTHORIZATION) {
        headers.insert(header::AUTHORIZATION, credential.clone());
    }
}

/// The header that carries the number of a request through the log.
const REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");

/// The name of the input that goes to a place of the path.
fn input_name(tool: &AgentTool, place: &str) -> String {
    let member = Member::path(place);
    let named = tool.places.iter().find(|(_, one)| **one == member);
    named.map_or_else(|| place.to_owned(), |(name, _)| name.clone())
}

/// A value of the path that nothing filled in.
fn still_named(address: &str) -> Option<&str> {
    let start = address.find('{')?;
    let end = start + address[start..].find('}')?;
    address.get(start + 1..end)
}

/// Every byte but letters, digits and `-._~` is written with its code in a value of the path.
const PATH_VALUE: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

fn body(
    tool: &AgentTool,
    operation: &ToolOperation,
    whole: Option<Value>,
    members: Map<String, Value>,
) -> Body {
    let value = match tool.note.body {
        Some(ToolBody::EmptyObject) => Some(json!({})),
        Some(ToolBody::Members) => Some(whole.unwrap_or(Value::Object(members))),
        None if operation.takes_body => Some(whole.unwrap_or(Value::Object(members))),
        Some(ToolBody::None) | None => None,
    };
    value.map_or_else(Body::empty, |value| Body::from(value.to_string()))
}

/// A value in the path, the query or a header, as the old server wrote it.
fn text(value: &Value) -> String {
    match value {
        Value::String(words) => words.clone(),
        Value::Array(values) => values.iter().map(text).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".to_owned(),
        other => ever_pinler_stable_json::canonical(other),
    }
}

/// Reads the answer whole.
pub(crate) async fn bytes_of(answer: Response) -> Vec<u8> {
    let read = to_bytes(answer.into_body(), usize::MAX).await;
    read.map_or_default(|bytes| bytes.to_vec())
}
