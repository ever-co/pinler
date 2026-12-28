// SPDX-License-Identifier: Apache-2.0
//! The answer as it is written: a stream of events, each a JSON piece of the answer, and `[DONE]` at the end. The text
//! is handed on as it comes; the calls of tools are put together from their pieces and read once the stream ends. Words
//! a model thinks before it answers are left out.

use std::collections::BTreeMap;

use ever_pinler_core::contract::{Answer, Pieces};
use ever_pinler_model_api::{ChatReply, Piece, Stop, ToolCall};
use ever_pinler_plugin_api::outbound::HttpStream;
use serde_json::{Map, Value};

use crate::failure;

/// The data of the last event of a stream.
const DONE: &str = "[DONE]";

/// Cuts a body into the data of its events as its pieces arrive. A line is read once it is whole, so a character cut
/// between two pieces stays whole.
#[derive(Debug, Default)]
pub(crate) struct Events {
    pending: Vec<u8>,
    data: Vec<String>,
}

impl Events {
    /// The data of the events these bytes complete.
    pub(crate) fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.pending.extend_from_slice(bytes);
        let mut done = Vec::new();
        while let Some(end) = self.pending.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            if let Some(event) = self.line(line.trim_end_matches(['\n', '\r'])) {
                done.push(event);
            }
        }
        done
    }

    /// The last event, when the body ends without the blank line after it.
    pub(crate) fn finish(&mut self) -> Option<String> {
        let rest = std::mem::take(&mut self.pending);
        let rest = String::from_utf8_lossy(&rest).into_owned();
        let last = self.line(rest.trim_end_matches('\r'));
        last.or_else(|| self.line(""))
    }

    fn line(&mut self, line: &str) -> Option<String> {
        if line.is_empty() {
            if self.data.is_empty() {
                return None;
            }
            return Some(std::mem::take(&mut self.data).join("\n"));
        }
        if let Some(value) = line.strip_prefix("data:") {
            let value = value.strip_prefix(' ').unwrap_or(value);
            self.data.push(value.to_owned());
        }
        None
    }
}

/// A call of a tool as its pieces come.
#[derive(Debug, Default)]
struct Call {
    id: String,
    name: String,
    arguments: String,
}

/// What the events said so far.
#[derive(Debug, Default)]
pub(crate) struct Reading {
    model: Option<String>,
    text: String,
    calls: BTreeMap<u64, Call>,
    finish: Option<String>,
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    done: bool,
}

fn text_of<'a>(value: &'a Value, name: &str) -> Option<&'a str> {
    value.get(name).and_then(Value::as_str)
}

impl Reading {
    /// Takes the data of one event, handing on the text it adds.
    pub(crate) async fn take(&mut self, data: &str, pieces: &mut dyn Pieces<Piece>) -> Answer<()> {
        let data = data.trim();
        if data == DONE {
            self.done = true;
            return Ok(());
        }
        if data.is_empty() {
            return Ok(());
        }
        let event: Value = serde_json::from_str(data)
            .map_err(|error| failure::invalid(format!("an event that is no JSON: {error}")))?;
        if let Some(error) = event.get("error") {
            return Err(failure::sent(error));
        }
        if let Some(model) = text_of(&event, "model") {
            self.model = Some(model.to_owned());
        }
        if let Some(usage) = event.get("usage").filter(|usage| usage.is_object()) {
            self.input_tokens = usage.get("prompt_tokens").and_then(Value::as_u64);
            self.output_tokens = usage.get("completion_tokens").and_then(Value::as_u64);
        }
        let choices = event.get("choices").and_then(Value::as_array);
        let first = choices.and_then(|choices| choices.first());
        let Some(choice) = first else {
            return Ok(());
        };
        if let Some(finish) = text_of(choice, "finish_reason") {
            self.finish = Some(finish.to_owned());
        }
        let delta = choice.get("delta").unwrap_or(&Value::Null);
        let calls = delta.get("tool_calls").and_then(Value::as_array);
        for piece in calls.into_iter().flatten() {
            self.add_call(piece);
        }
        let Some(text) = text_of(delta, "content").filter(|text| !text.is_empty()) else {
            return Ok(());
        };
        self.text.push_str(text);
        pieces
            .piece(Piece {
                text: text.to_owned(),
            })
            .await
    }

    fn add_call(&mut self, piece: &Value) {
        let index = piece
            .get("index")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        let call = self.calls.entry(index).or_default();
        if let Some(id) = text_of(piece, "id") {
            id.clone_into(&mut call.id);
        }
        let function = piece.get("function").unwrap_or(&Value::Null);
        if let Some(name) = text_of(function, "name") {
            call.name.push_str(name);
        }
        if let Some(arguments) = text_of(function, "arguments") {
            call.arguments.push_str(arguments);
        }
    }

    /// The whole answer, once the stream ended.
    pub(crate) fn reply(self) -> Answer<ChatReply> {
        if !self.done && self.finish.is_none() {
            return Err(failure::cut("the stream ended before the answer did"));
        }
        let calls: Answer<Vec<ToolCall>> = self.calls.into_values().map(tool_call).collect();
        let tool_calls = calls?;
        let stop = match self.finish.as_deref() {
            Some("content_filter") => return Err(failure::declined()),
            Some("length") => Stop::TokenLimit,
            Some("tool_calls" | "function_call") => Stop::ToolCalls,
            // Some servers say they stopped when they stopped to call a tool.
            Some("stop") if !tool_calls.is_empty() => Stop::ToolCalls,
            Some("stop") => Stop::Finished,
            _ => Stop::Other,
        };
        Ok(ChatReply {
            text: self.text,
            tool_calls,
            model: self.model,
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
            stop,
        })
    }
}

/// A call put together, its input read as JSON.
fn tool_call(call: Call) -> Answer<ToolCall> {
    let input = if call.arguments.trim().is_empty() {
        Value::Object(Map::new())
    } else {
        let read = serde_json::from_str(&call.arguments);
        read.map_err(|error| failure::invalid(format!("the input of a tool is no JSON: {error}")))?
    };
    Ok(ToolCall {
        id: call.id,
        name: call.name,
        input,
    })
}

/// Reads a stream to its end, handing on its text as it comes.
pub(crate) async fn read(stream: HttpStream, pieces: &mut dyn Pieces<Piece>) -> Answer<ChatReply> {
    let mut body = stream.body;
    let mut events = Events::default();
    let mut reading = Reading::default();
    while let Some(bytes) = body
        .next()
        .await
        .map_err(|error| failure::unreached(&error))?
    {
        for data in events.push(&bytes) {
            reading.take(&data, pieces).await?;
        }
    }
    if let Some(data) = events.finish() {
        reading.take(&data, pieces).await?;
    }
    reading.reply()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_cut_at_blank_lines_whatever_the_pieces() {
        let body = ": keep-alive\n\ndata: {\"text\":\"Café\"}\r\n\r\ndata: [DONE]";
        let bytes = body.as_bytes();
        for size in [1, 2, 5, bytes.len()] {
            let mut events = Events::default();
            let mut found: Vec<String> = Vec::new();
            for piece in bytes.chunks(size) {
                found.extend(events.push(piece));
            }
            found.extend(events.finish());
            assert_eq!(found, ["{\"text\":\"Café\"}", "[DONE]"], "pieces of {size}");
        }
    }

    #[tokio::test]
    async fn a_server_that_says_stop_to_call_a_tool_calls_it() {
        let events = [
            r#"{"model":"made-up-model","choices":[{"index":0,"delta":{"role":"assistant","tool_calls":[{"index":0,"id":"call-1","type":"function","function":{"name":"opening_hours","arguments":""}}]}}]}"#,
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"place\":"}}]}}]}"#,
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"the salon\"}"}}]},"finish_reason":"stop"}]}"#,
        ];
        let mut reading = Reading::default();
        let mut pieces: Vec<Piece> = Vec::new();
        for data in events {
            reading.take(data, &mut pieces).await.expect("an event");
        }
        let reply = reading.reply().expect("an answer without [DONE]");
        assert_eq!(reply.stop, Stop::ToolCalls);
        assert_eq!(
            reply.tool_calls[0].input,
            serde_json::json!({ "place": "the salon" })
        );
        assert_eq!(pieces, []);
    }

    #[tokio::test]
    async fn a_stream_cut_before_its_end_is_no_answer() {
        let mut reading = Reading::default();
        let started = r#"{"choices":[{"index":0,"delta":{"content":"Open on"}}]}"#;
        reading
            .take(started, &mut Vec::new())
            .await
            .expect("an event");
        let cut = reading.reply().expect_err("a cut answer");
        assert_eq!(cut.person.as_deref(), Some(failure::LOST));
    }

    #[tokio::test]
    async fn a_filtered_answer_is_declined() {
        let mut reading = Reading::default();
        let filtered = r#"{"choices":[{"index":0,"delta":{},"finish_reason":"content_filter"}]}"#;
        reading
            .take(filtered, &mut Vec::new())
            .await
            .expect("an event");
        let declined = reading.reply().expect_err("declined");
        assert_eq!(declined.person.as_deref(), Some(failure::DECLINED));
    }
}
