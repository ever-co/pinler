// SPDX-License-Identifier: Apache-2.0
//! One session with a tool server: the greeting, the note that the client is ready, and the call of one tool. Answers
//! come as JSON or as a stream of events; the one with the id of the request is read.

use std::sync::Arc;
use std::time::Duration;

use ever_pinler_core::contract::CallError;
use ever_pinler_plugin_api::outbound::{
    Bytes, CallOptions, HttpAnswer, HttpRequest, Method, Outbound, OutboundError, Reason, Redirects,
};
use ever_pinler_tool_runner_api::{
    BROKEN_ANSWER, BUSY, INPUT_REFUSED, KEY_REFUSED, NOT_REACHED, PROVIDER_FAILED, REFUSED,
    TOO_MANY_REQUESTS,
};
use ever_pinler_tool_template::{Call, Credentials};
use serde_json::{Map, Value, json};

/// The version of the protocol asked for.
pub(crate) const PROTOCOL: &str = "2025-06-18";
/// The most an answer may hold.
const LARGEST_ANSWER: u64 = 16 * 1024 * 1024;
/// The header that carries the session.
const SESSION: &str = "Mcp-Session-Id";
/// The request that greets the server, and the one that calls the tool.
const GREETING: u64 = 1;
const TOOL_CALL: u64 = 2;

/// The calls of one run.
pub(crate) struct Session<'a> {
    outbound: &'a Arc<dyn Outbound>,
    base: HttpRequest,
    credentials: &'a Credentials,
    /// The id the server gave the session, sent with every later call.
    id: Option<String>,
    version: Option<String>,
    calls: u32,
}

impl<'a> Session<'a> {
    /// A session at the address of the call, with its headers, which hold the key where the service sends one.
    pub(crate) fn new(
        outbound: &'a Arc<dyn Outbound>,
        made: &Call,
        longest: Duration,
        credentials: &'a Credentials,
    ) -> Self {
        let mut base = HttpRequest::new(Method::Post, made.url.clone());
        base.headers.clone_from(&made.headers);
        base.headers.retain(|(name, _)| !is_ours(name));
        base.headers
            .push(("Content-Type".to_owned(), "application/json".to_owned()));
        let accepts = "application/json, text/event-stream".to_owned();
        base.headers.push(("Accept".to_owned(), accepts));
        let base = base.options(CallOptions {
            timeout_ms: u64::try_from(longest.as_millis())
                .unwrap_or(u64::MAX)
                .max(1),
            max_bytes: LARGEST_ANSWER,
            redirects: Redirects::Return,
            web_ports_only: true,
            ..CallOptions::default()
        });
        Self {
            outbound,
            base,
            credentials,
            id: None,
            version: None,
            calls: 0,
        }
    }

    /// How many calls went out.
    pub(crate) const fn calls(&self) -> u32 {
        self.calls
    }

    /// Greets the server and tells it the client is ready.
    pub(crate) async fn open(&mut self) -> Result<(), CallError> {
        let greeting = json!({
            "jsonrpc": "2.0",
            "id": GREETING,
            "method": "initialize",
            "params": {
                "protocolVersion": PROTOCOL,
                "capabilities": {},
                "clientInfo": { "name": "pinler", "version": "0.1.0" }
            }
        });
        let answer = self.send(&greeting, Step::Greeting).await?;
        self.id = answer.header(SESSION).map(str::to_owned);
        let result = self.result_of(&answer, Step::Greeting)?;
        let version = result.get("protocolVersion").and_then(Value::as_str);
        self.version = Some(version.unwrap_or(PROTOCOL).to_owned());
        let ready = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        self.send(&ready, Step::Greeting).await?;
        Ok(())
    }

    /// Runs the tool with the input as it is, and gives what it answered: its structured content, the value its only
    /// text holds, or its texts.
    pub(crate) async fn run(
        &mut self,
        name: &str,
        input: &Map<String, Value>,
    ) -> Result<Value, CallError> {
        let call = json!({
            "jsonrpc": "2.0",
            "id": TOOL_CALL,
            "method": "tools/call",
            "params": { "name": name, "arguments": input }
        });
        let answer = self.send(&call, Step::ToolCall).await?;
        let result = self.result_of(&answer, Step::ToolCall)?;
        let texts = texts_of(&result);
        if result.get("isError").and_then(Value::as_bool) == Some(true) {
            let log = self
                .credentials
                .hidden_in(&format!("the tool says it failed: {}", texts.join(" ")));
            return Err(CallError::permanent(PROVIDER_FAILED, log));
        }
        if let Some(structured) = result.get("structuredContent") {
            return Ok(structured.clone());
        }
        if let [only] = texts.as_slice()
            && let Ok(value) = serde_json::from_str::<Value>(only)
        {
            return Ok(value);
        }
        Ok(json!({ "text": texts.join("\n") }))
    }

    async fn send(&mut self, message: &Value, step: Step) -> Result<HttpAnswer, CallError> {
        let mut request = self.base.clone();
        request.body = Bytes(message.to_string().into_bytes());
        if let Some(id) = &self.id {
            request.headers.push((SESSION.to_owned(), id.clone()));
        }
        if let Some(version) = &self.version {
            request
                .headers
                .push(("MCP-Protocol-Version".to_owned(), version.clone()));
        }
        self.calls += 1;
        let answer = self.outbound.send(request).await;
        let answer = answer.map_err(|error| failed(&error, self.credentials, step))?;
        match answer.status {
            200..=299 => Ok(answer),
            401 | 403 => Err(CallError::halt(
                KEY_REFUSED,
                "the tool server refused the key",
            )),
            425 | 429 => {
                let mut error = CallError::permanent(
                    TOO_MANY_REQUESTS,
                    "the tool server takes no more calls now",
                );
                error.wait_seconds = answer
                    .header("retry-after")
                    .and_then(|wait| wait.trim().parse().ok());
                Err(error)
            }
            300..=399 | 408 | 500..=599 if step == Step::ToolCall => {
                Err(CallError::outcome_unknown(format!(
                    "the tool server answered {} to the call of its tool, which may have run",
                    answer.status
                )))
            }
            300..=399 => Err(CallError::permanent(
                PROVIDER_FAILED,
                "the tool server leads elsewhere",
            )),
            500..=599 => Err(CallError::permanent(
                BUSY,
                format!("the tool server answered {}", answer.status),
            )),
            status => Err(CallError::permanent(
                PROVIDER_FAILED,
                format!("the tool server answered {status}"),
            )),
        }
    }

    /// The result of the request of this step, from a JSON answer or a stream of events.
    fn result_of(&self, answer: &HttpAnswer, step: Step) -> Result<Value, CallError> {
        let text = String::from_utf8_lossy(&answer.body.0);
        let is_stream = answer
            .header("content-type")
            .is_some_and(|kind| kind.starts_with("text/event-stream"));
        let messages = if is_stream {
            events_of(&text)
        } else {
            listed(serde_json::from_str(&text).ok())
        };
        let ours = messages
            .into_iter()
            .find(|message| message.get("id").and_then(Value::as_u64) == Some(step.id()));
        let Some(mut message) = ours else {
            return Err(step.unreadable("the tool server gave no answer to the call"));
        };
        if let Some(error) = message.get("error") {
            return Err(self.refusal(error));
        }
        Ok(message.get_mut("result").map_or_default(Value::take))
    }

    fn refusal(&self, error: &Value) -> CallError {
        let said = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let log = self
            .credentials
            .hidden_in(&format!("the tool server refused: {said}"));
        match error.get("code").and_then(Value::as_i64) {
            Some(-32602) => CallError::permanent(INPUT_REFUSED, log)
                .person("The tool server refused the input. Check it and run the tool again."),
            Some(-32601) => CallError::permanent(REFUSED, log),
            _ => CallError::permanent(PROVIDER_FAILED, log),
        }
    }
}

/// Which call went out: a lost greeting can be tried again, a lost tool call cannot, as it may have been made.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Greeting,
    ToolCall,
}

impl Step {
    const fn id(self) -> u64 {
        match self {
            Self::Greeting => GREETING,
            Self::ToolCall => TOOL_CALL,
        }
    }

    /// An answer nobody can read. After the call of a tool it leaves open what the tool did; a greeting runs none.
    fn unreadable(self, log: impl Into<String>) -> CallError {
        let code = match self {
            Self::Greeting => PROVIDER_FAILED,
            Self::ToolCall => BROKEN_ANSWER,
        };
        CallError::permanent(code, log)
    }
}

fn failed(error: &OutboundError, credentials: &Credentials, step: Step) -> CallError {
    let log = credentials.hidden_in(&error.log);
    match (error.reason, step) {
        (Reason::TimedOut | Reason::ConnectionClosed | Reason::Other, Step::ToolCall) => {
            CallError::outcome_unknown(log)
        }
        (Reason::TimedOut | Reason::ConnectionClosed | Reason::Other, Step::Greeting) => {
            CallError::permanent(BUSY, log)
        }
        (Reason::TooLarge, _) => step.unreadable(format!("the answer is too large: {log}")),
        (Reason::RedirectRefused | Reason::TooManyRedirects, _) => step.unreadable(log),
        (reason, _) if reason.reached_nobody() => CallError::permanent(NOT_REACHED, log),
        _ => CallError::permanent(REFUSED, format!("the call was not made: {log}")),
    }
}

/// Headers the session writes itself.
fn is_ours(name: &str) -> bool {
    [
        "content-type",
        "accept",
        "mcp-session-id",
        "mcp-protocol-version",
    ]
    .iter()
    .any(|ours| name.eq_ignore_ascii_case(ours))
}

/// The messages of a stream of events: the data of each event, read as JSON.
fn events_of(text: &str) -> Vec<Value> {
    let mut messages = Vec::new();
    for event in text.replace("\r\n", "\n").split("\n\n") {
        let data: Vec<&str> = event
            .lines()
            .filter_map(|line| line.strip_prefix("data:"))
            .map(|data| data.strip_prefix(' ').unwrap_or(data))
            .collect();
        if data.is_empty() {
            continue;
        }
        messages.extend(listed(serde_json::from_str(&data.join("\n")).ok()));
    }
    messages
}

/// One message, or the messages of a batch.
fn listed(value: Option<Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(messages)) => messages,
        Some(message) => vec![message],
        None => Vec::new(),
    }
}

/// The texts of the content of a result.
fn texts_of(result: &Value) -> Vec<String> {
    let content = result
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let texts = content.filter(|part| part.get("type").and_then(Value::as_str) == Some("text"));
    texts
        .filter_map(|part| part.get("text").and_then(Value::as_str))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_of_a_stream_is_read_from_its_data() {
        let stream = "event: message\r\nid: 7\r\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\r\n\r\ndata: {\"jsonrpc\":\"2.0\",\r\ndata: \"id\":2,\"result\":{}}\r\n\r\n";
        let messages = events_of(stream);
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[1]["id"], 2);
        let result = json!({ "content": [{ "type": "image", "data": "" }, { "type": "text", "text": "Roe" }] });
        assert_eq!(texts_of(&result), ["Roe"]);
    }
}
