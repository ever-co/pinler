// SPDX-License-Identifier: Apache-2.0
//! What a request says in the messages interface, and how a page of models reads.
//!
//! The instructions go apart in `system`, joined by a blank line. The results of tools go back in the turn of the person,
//! all the results of one turn of the model together, and the turns of one side that follow each other are joined. The
//! model thinks as much as the question needs. A temperature is left out: the version of the interface this plugin
//! speaks takes none, and the models of today sample only one way.

use ever_pinler_core::contract::Answer;
use ever_pinler_model_api::{ChatRequest, Message, ModelInfo, Role, Tool};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::failure;

/// The version of the interface the requests are written for.
pub(crate) const VERSION: &str = "2026-10-21";

/// The body of a request for this model, its answer streamed.
pub(crate) fn body(request: &ChatRequest, model: &str) -> Answer<Value> {
    let instructions: Vec<&str> = request
        .messages
        .iter()
        .filter(|message| message.role == Role::System)
        .map(|message| message.content.trim())
        .filter(|text| !text.is_empty())
        .collect();
    let mut body = json!({
        "model": model,
        "max_tokens": request.max_tokens,
        "thinking": { "type": "adaptive" },
        "stream": true,
        "messages": turns(&request.messages)?,
    });
    if !instructions.is_empty() {
        body["system"] = json!(instructions.join("\n\n"));
    }
    if !request.tools.is_empty() {
        body["tools"] = request.tools.iter().map(tool).collect();
    }
    if let Some(schema) = &request.schema {
        body["output_config"] = json!({ "format": { "type": "json_schema", "schema": schema } });
    }
    Ok(body)
}

fn tool(tool: &Tool) -> Value {
    json!({ "name": tool.name, "description": tool.description, "input_schema": tool.input })
}

/// The turns of the conversation, the instructions left out.
fn turns(messages: &[Message]) -> Answer<Vec<Value>> {
    let mut turns: Vec<(&str, Vec<Value>)> = Vec::new();
    for message in messages {
        let (side, blocks) = match message.role {
            Role::System => continue,
            Role::User => ("user", asked(message)),
            Role::Assistant => ("assistant", said(message)),
            Role::Tool => ("user", vec![result(message)?]),
        };
        if blocks.is_empty() {
            continue;
        }
        match turns.last_mut() {
            Some((last, kept)) if *last == side => kept.extend(blocks),
            _ => turns.push((side, blocks)),
        }
    }
    let turns = turns
        .into_iter()
        .map(|(side, content)| json!({ "role": side, "content": content }));
    Ok(turns.collect())
}

/// A block of text, unless it is empty: the interface refuses an empty one.
fn text(content: &str) -> Option<Value> {
    let has_words = !content.trim().is_empty();
    has_words.then(|| json!({ "type": "text", "text": content }))
}

/// What the person asks: the pictures first, then the words.
fn asked(message: &Message) -> Vec<Value> {
    let pictures = message.images.iter().map(|image| {
        let source =
            json!({ "type": "base64", "media_type": image.media_type, "data": image.data });
        json!({ "type": "image", "source": source })
    });
    pictures.chain(text(&message.content)).collect()
}

/// What the model said in an earlier turn: its words, then the tools it called.
fn said(message: &Message) -> Vec<Value> {
    let calls = message.tool_calls.iter().map(
        |call| json!({ "type": "tool_use", "id": call.id, "name": call.name, "input": call.input }),
    );
    text(&message.content).into_iter().chain(calls).collect()
}

/// The result of a tool, tied to the call it answers.
fn result(message: &Message) -> Answer<Value> {
    let Some(call) = &message.answers_call else {
        let log = "the result of a tool names no call";
        return Err(failure::rejected(log));
    };
    let mut block = json!({ "type": "tool_result", "tool_use_id": call });
    if !message.content.is_empty() {
        block["content"] = json!(message.content);
    }
    Ok(block)
}

/// One page of the models the service offers.
#[derive(Debug, Deserialize)]
pub(crate) struct ModelsPage {
    #[serde(default)]
    data: Vec<Offered>,
    #[serde(default)]
    pub(crate) has_more: bool,
    #[serde(default)]
    pub(crate) last_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Offered {
    id: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    max_input_tokens: Option<u64>,
}

impl ModelsPage {
    /// The models of the page, a name kept only where it says more than the id.
    pub(crate) fn models(self) -> Vec<ModelInfo> {
        let models = self.data.into_iter().map(|offered| {
            let name = offered.display_name.filter(|name| *name != offered.id);
            ModelInfo {
                id: offered.id,
                name,
                context_tokens: offered.max_input_tokens,
            }
        });
        models.collect()
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_model_api::{Image, ToolCall};

    use super::*;

    #[test]
    fn a_conversation_with_tools_is_written_as_the_interface_reads_it() {
        let mut called = Message::new(Role::Assistant, "Let me look.");
        called.tool_calls = vec![
            ToolCall {
                id: "call-1".to_owned(),
                name: "list_projects".to_owned(),
                input: json!({}),
            },
            ToolCall {
                id: "call-2".to_owned(),
                name: "list_sites".to_owned(),
                input: json!({ "limit": 5 }),
            },
        ];
        let mut first = Message::new(Role::Tool, "[]");
        first.answers_call = Some("call-1".to_owned());
        let mut second = Message::new(Role::Tool, "");
        second.answers_call = Some("call-2".to_owned());
        let picture = Image {
            media_type: "image/png".to_owned(),
            data: "iVBORw0KGgo=".to_owned(),
        };
        let messages = vec![
            Message::system("Answer briefly."),
            Message::system("The workspace is Harbor Cafe."),
            Message::user("What is on the page?").image(picture),
            called,
            first,
            second,
        ];
        let tool = Tool {
            name: "list_projects".to_owned(),
            description: "The projects.".to_owned(),
            input: json!({ "type": "object" }),
        };
        let mut request = ChatRequest::new(messages, 900)
            .tools(vec![tool])
            .temperature(0.2);
        request.schema = Some(json!({ "type": "object" }));
        let written = body(&request, "claude-sonnet-5-5").expect("a body");
        let expected = json!({
            "model": "claude-sonnet-5-5",
            "max_tokens": 900,
            "thinking": { "type": "adaptive" },
            "stream": true,
            "system": "Answer briefly.\n\nThe workspace is Harbor Cafe.",
            "messages": [
                { "role": "user", "content": [
                    { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": "iVBORw0KGgo=" } },
                    { "type": "text", "text": "What is on the page?" },
                ] },
                { "role": "assistant", "content": [
                    { "type": "text", "text": "Let me look." },
                    { "type": "tool_use", "id": "call-1", "name": "list_projects", "input": {} },
                    { "type": "tool_use", "id": "call-2", "name": "list_sites", "input": { "limit": 5 } },
                ] },
                { "role": "user", "content": [
                    { "type": "tool_result", "tool_use_id": "call-1", "content": "[]" },
                    { "type": "tool_result", "tool_use_id": "call-2" },
                ] },
            ],
            "tools": [{ "name": "list_projects", "description": "The projects.", "input_schema": { "type": "object" } }],
            "output_config": { "format": { "type": "json_schema", "schema": { "type": "object" } } },
        });
        assert_eq!(written, expected);
    }

    #[test]
    fn a_result_that_names_no_call_is_refused() {
        let orphan = Message::new(Role::Tool, "[]");
        let request = ChatRequest::new(vec![Message::user("Hi"), orphan], 100);
        let refused = body(&request, "claude-sonnet-5-5").expect_err("refused");
        assert_eq!(refused.person.as_deref(), Some(failure::REJECTED));
    }

    #[test]
    fn a_page_of_models_keeps_a_name_only_where_it_says_more() {
        let page: ModelsPage = serde_json::from_value(json!({
            "data": [
                { "type": "model", "id": "made-up-model", "display_name": "Made-up model", "max_input_tokens": 200_000 },
                { "type": "model", "id": "made-up-small", "display_name": "made-up-small" },
            ],
            "has_more": false,
            "last_id": "made-up-small",
        }))
        .expect("a page");
        let models = page.models();
        assert_eq!(models[0].name.as_deref(), Some("Made-up model"));
        assert_eq!(models[0].context_tokens, Some(200_000));
        assert_eq!(models[1].name, None);
    }
}
