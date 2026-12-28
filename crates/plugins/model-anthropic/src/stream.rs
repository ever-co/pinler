// SPDX-License-Identifier: Apache-2.0
//! The answer as it is written: a stream of events, each a JSON object with its `type`. The text is handed on in pieces
//! as it comes; the calls of tools are put together from their pieces and read once the stream ends.

use std::collections::BTreeMap;

use ever_pinler_core::contract::{Answer, Pieces};
use ever_pinler_model_api::{ChatReply, Piece, Stop, ToolCall};
use ever_pinler_plugin_api::outbound::HttpStream;
use serde_json::{Map, Value};

use crate::failure;

/// One event: the data of its lines joined.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Event {
    pub(crate) data: String,
}

/// Cuts a body into events as its pieces arrive. A line is read once it is whole, so a character cut between two pieces
/// stays whole.
#[derive(Debug, Default)]
pub(crate) struct Events {
    pending: Vec<u8>,
    data: Vec<String>,
}

impl Events {
    /// The events these bytes complete.
    pub(crate) fn push(&mut self, bytes: &[u8]) -> Vec<Event> {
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
    pub(crate) fn finish(&mut self) -> Option<Event> {
        let rest = std::mem::take(&mut self.pending);
        let rest = String::from_utf8_lossy(&rest).into_owned();
        let last = self.line(rest.trim_end_matches('\r'));
        last.or_else(|| self.line(""))
    }

    fn line(&mut self, line: &str) -> Option<Event> {
        if line.is_empty() {
            if self.data.is_empty() {
                return None;
            }
            let data = std::mem::take(&mut self.data).join("\n");
            return Some(Event { data });
        }
        if let Some(value) = line.strip_prefix("data:") {
            let value = value.strip_prefix(' ').unwrap_or(value);
            self.data.push(value.to_owned());
        }
        None
    }
}

/// A block of the answer as it is being written.
#[derive(Debug)]
enum Block {
    Text(String),
    Call {
        id: String,
        name: String,
        pieces: String,
        given: Option<Value>,
    },
    Other,
}

/// What the events said so far.
#[derive(Debug, Default)]
pub(crate) struct Reading {
    model: Option<String>,
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    stop: Option<String>,
    blocks: BTreeMap<u64, Block>,
    ended: bool,
}

fn text_of(value: &Value, name: &str) -> String {
    let found = value.get(name).and_then(Value::as_str);
    found.unwrap_or_default().to_owned()
}

/// The tokens of the request, those read from the cache and written to it included.
fn input_of(usage: &Value) -> Option<u64> {
    let counted = [
        "input_tokens",
        "cache_creation_input_tokens",
        "cache_read_input_tokens",
    ]
    .iter()
    .filter_map(|name| usage.get(*name).and_then(Value::as_u64));
    counted.reduce(|sum, more| sum + more)
}

impl Reading {
    /// Takes one event, handing on the text it adds.
    pub(crate) async fn take(
        &mut self,
        event: &Event,
        pieces: &mut dyn Pieces<Piece>,
    ) -> Answer<()> {
        if event.data.trim().is_empty() {
            return Ok(());
        }
        let data: Value = serde_json::from_str(&event.data)
            .map_err(|error| failure::invalid(format!("an event that is no JSON: {error}")))?;
        let index = data
            .get("index")
            .and_then(Value::as_u64)
            .unwrap_or_default();
        match data.get("type").and_then(Value::as_str).unwrap_or_default() {
            "message_start" => self.start(data.get("message").unwrap_or(&Value::Null)),
            "content_block_start" => {
                let block = data.get("content_block").unwrap_or(&Value::Null);
                let written = self.open(index, block);
                say(pieces, written).await?;
            }
            "content_block_delta" => {
                let delta = data.get("delta").unwrap_or(&Value::Null);
                let written = self.add(index, delta);
                say(pieces, written).await?;
            }
            "message_delta" => self.close(&data),
            "message_stop" => self.ended = true,
            "error" => {
                let error = data.get("error").unwrap_or(&Value::Null);
                return Err(failure::sent(
                    &text_of(error, "type"),
                    &text_of(error, "message"),
                ));
            }
            _ => {}
        }
        Ok(())
    }

    fn start(&mut self, message: &Value) {
        self.model = message
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let usage = message.get("usage").unwrap_or(&Value::Null);
        self.input_tokens = input_of(usage);
        self.output_tokens = usage.get("output_tokens").and_then(Value::as_u64);
    }

    /// Opens a block, and gives back the text it starts with.
    fn open(&mut self, index: u64, block: &Value) -> String {
        let (opened, written) = match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                let text = text_of(block, "text");
                (Block::Text(text.clone()), text)
            }
            Some("tool_use") => {
                let given = block.get("input").filter(|input| !is_empty(input)).cloned();
                let call = Block::Call {
                    id: text_of(block, "id"),
                    name: text_of(block, "name"),
                    pieces: String::new(),
                    given,
                };
                (call, String::new())
            }
            _ => (Block::Other, String::new()),
        };
        self.blocks.insert(index, opened);
        written
    }

    /// Adds a piece to its block, and gives back the text it adds.
    fn add(&mut self, index: u64, delta: &Value) -> String {
        let Some(block) = self.blocks.get_mut(&index) else {
            return String::new();
        };
        match (block, delta.get("type").and_then(Value::as_str)) {
            (Block::Text(text), Some("text_delta")) => {
                let more = text_of(delta, "text");
                text.push_str(&more);
                more
            }
            (Block::Call { pieces, .. }, Some("input_json_delta")) => {
                pieces.push_str(&text_of(delta, "partial_json"));
                String::new()
            }
            _ => String::new(),
        }
    }

    fn close(&mut self, data: &Value) {
        let delta = data.get("delta").unwrap_or(&Value::Null);
        if let Some(stop) = delta.get("stop_reason").and_then(Value::as_str) {
            self.stop = Some(stop.to_owned());
        }
        let usage = data.get("usage").unwrap_or(&Value::Null);
        if let Some(output) = usage.get("output_tokens").and_then(Value::as_u64) {
            self.output_tokens = Some(output);
        }
        if let Some(input) = input_of(usage) {
            self.input_tokens = Some(input);
        }
    }

    /// The whole answer, once the stream ended.
    pub(crate) fn reply(self) -> Answer<ChatReply> {
        if !self.ended {
            return Err(failure::cut("the stream ended before its last event"));
        }
        let stop = match self.stop.as_deref() {
            Some("refusal") => return Err(failure::declined()),
            Some("end_turn" | "stop_sequence") => Stop::Finished,
            Some("max_tokens" | "model_context_window_exceeded") => Stop::TokenLimit,
            Some("tool_use") => Stop::ToolCalls,
            _ => Stop::Other,
        };
        let mut text = String::new();
        let mut tool_calls = Vec::new();
        for block in self.blocks.into_values() {
            match block {
                Block::Text(more) => text.push_str(&more),
                Block::Call {
                    id,
                    name,
                    pieces,
                    given,
                } => tool_calls.push(ToolCall {
                    id,
                    name,
                    input: input(&pieces, given)?,
                }),
                Block::Other => {}
            }
        }
        Ok(ChatReply {
            text,
            tool_calls,
            model: self.model,
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
            stop,
        })
    }
}

fn is_empty(value: &Value) -> bool {
    value.as_object().is_some_and(Map::is_empty) || value.is_null()
}

/// What a tool is given: its pieces read as JSON, or what its block began with.
fn input(pieces: &str, given: Option<Value>) -> Answer<Value> {
    if pieces.trim().is_empty() {
        return Ok(given.unwrap_or_else(|| Value::Object(Map::new())));
    }
    serde_json::from_str(pieces)
        .map_err(|error| failure::invalid(format!("the input of a tool is no JSON: {error}")))
}

async fn say(pieces: &mut dyn Pieces<Piece>, text: String) -> Answer<()> {
    if text.is_empty() {
        return Ok(());
    }
    pieces.piece(Piece { text }).await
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
        for event in events.push(&bytes) {
            reading.take(&event, pieces).await?;
        }
    }
    if let Some(event) = events.finish() {
        reading.take(&event, pieces).await?;
    }
    reading.reply()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_cut_at_blank_lines_whatever_the_pieces() {
        let body = "event: ping\ndata: {\"type\": \"ping\"}\n\n: a comment\r\ndata: {\"text\":\r\ndata: \"Café\"}\r\n\r\ndata: last";
        let bytes = body.as_bytes();
        for size in [1, 2, 3, 7, bytes.len()] {
            let mut events = Events::default();
            let mut found: Vec<String> = Vec::new();
            for piece in bytes.chunks(size) {
                found.extend(events.push(piece).into_iter().map(|event| event.data));
            }
            found.extend(events.finish().map(|event| event.data));
            assert_eq!(
                found,
                ["{\"type\": \"ping\"}", "{\"text\":\n\"Café\"}", "last"],
                "pieces of {size}"
            );
        }
    }

    #[tokio::test]
    async fn a_stream_without_its_last_event_is_no_answer() {
        let mut reading = Reading::default();
        let started = Event {
            data: r#"{"type":"content_block_start","index":0,"content_block":{"type":"text","text":"Hi"}}"#.to_owned(),
        };
        let mut pieces: Vec<Piece> = Vec::new();
        reading.take(&started, &mut pieces).await.expect("an event");
        assert_eq!(
            pieces,
            [Piece {
                text: "Hi".to_owned()
            }]
        );
        let cut = reading.reply().expect_err("a cut answer");
        assert_eq!(cut.person.as_deref(), Some(failure::LOST));
    }

    #[test]
    fn a_tool_is_given_its_pieces_or_what_its_block_began_with() {
        let read = input(r#"{"place": "the salon"}"#, None).expect("an input");
        assert_eq!(read, serde_json::json!({ "place": "the salon" }));
        let given = Some(serde_json::json!({ "id": 3 }));
        assert_eq!(
            input("  ", given).expect("given"),
            serde_json::json!({ "id": 3 })
        );
        assert_eq!(input("", None).expect("nothing"), serde_json::json!({}));
        assert!(input(r#"{"place": "the sal"#, None).is_err());
    }
}
