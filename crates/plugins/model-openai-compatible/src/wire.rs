// SPDX-License-Identifier: Apache-2.0
//! What a request says in the chat interface, and how a list of models reads.
//!
//! Every message keeps its place and its role. A message with pictures sends its words and its pictures as parts, the
//! pictures as data addresses. A call of a tool carries its input as JSON text, and its result answers the call by its
//! id. A schema asks for an answer in JSON that follows it; how far a server holds to it is its own, so the caller
//! checks the answer.

use ever_pinler_core::contract::Answer;
use ever_pinler_model_api::{ChatRequest, Message, ModelInfo, Role, Tool};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::failure;

/// The body of a request for this model, its answer streamed with the counts at its end.
pub(crate) fn body(request: &ChatRequest, model: &str) -> Answer<Value> {
    let messages: Answer<Vec<Value>> = request.messages.iter().map(message).collect();
    let mut body = json!({
        "model": model,
        "max_tokens": request.max_tokens,
        "stream": true,
        "stream_options": { "include_usage": true },
        "messages": messages?,
    });
    if !request.tools.is_empty() {
        body["tools"] = request.tools.iter().map(tool).collect();
    }
    if let Some(schema) = &request.schema {
        let format = json!({ "name": "answer", "schema": schema });
        body["response_format"] = json!({ "type": "json_schema", "json_schema": format });
    }
    if let Some(temperature) = request.temperature {
        body["temperature"] = json!(temperature);
    }
    Ok(body)
}

fn tool(tool: &Tool) -> Value {
    let function = json!({
        "name": tool.name,
        "description": tool.description,
        "parameters": tool.input,
    });
    json!({ "type": "function", "function": function })
}

fn message(message: &Message) -> Answer<Value> {
    let written = match message.role {
        Role::System => json!({ "role": "system", "content": message.content }),
        Role::User => json!({ "role": "user", "content": asked(message) }),
        Role::Assistant => said(message),
        Role::Tool => result(message)?,
    };
    Ok(written)
}

/// What the person asks: plain words, or the words and then the pictures as parts.
fn asked(message: &Message) -> Value {
    if message.images.is_empty() {
        return json!(message.content);
    }
    let words = json!({ "type": "text", "text": message.content });
    let pictures = message.images.iter().map(|image| {
        let address = format!("data:{};base64,{}", image.media_type, image.data);
        json!({ "type": "image_url", "image_url": { "url": address } })
    });
    std::iter::once(words).chain(pictures).collect()
}

/// What the model said in an earlier turn, with the tools it called.
fn said(message: &Message) -> Value {
    let mut said = json!({ "role": "assistant", "content": message.content });
    if !message.tool_calls.is_empty() {
        let calls = message.tool_calls.iter().map(|call| {
            let function = json!({ "name": call.name, "arguments": call.input.to_string() });
            json!({ "id": call.id, "type": "function", "function": function })
        });
        said["tool_calls"] = calls.collect();
    }
    said
}

/// The result of a tool, tied to the call it answers.
fn result(message: &Message) -> Answer<Value> {
    let Some(call) = &message.answers_call else {
        return Err(failure::rejected("the result of a tool names no call"));
    };
    Ok(json!({ "role": "tool", "tool_call_id": call, "content": message.content }))
}

/// The list of models a server offers.
#[derive(Debug, Deserialize)]
pub(crate) struct ModelList {
    #[serde(default)]
    data: Vec<Offered>,
}

#[derive(Debug, Deserialize)]
struct Offered {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    context_length: Option<u64>,
}

impl ModelList {
    /// The models, a name kept only where it says more than the id.
    pub(crate) fn models(self) -> Vec<ModelInfo> {
        let models = self.data.into_iter().map(|offered| {
            let name = offered.name.filter(|name| *name != offered.id);
            ModelInfo {
                id: offered.id,
                name,
                context_tokens: offered.context_length,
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
        let mut called = Message::new(Role::Assistant, "");
        called.tool_calls = vec![ToolCall {
            id: "call-1".to_owned(),
            name: "list_projects".to_owned(),
            input: json!({ "limit": 5 }),
        }];
        let mut result = Message::new(Role::Tool, "[]");
        result.answers_call = Some("call-1".to_owned());
        let picture = Image {
            media_type: "image/png".to_owned(),
            data: "iVBORw0KGgo=".to_owned(),
        };
        let messages = vec![
            Message::system("Answer briefly."),
            Message::user("What is on the page?").image(picture),
            called,
            result,
        ];
        let tool = Tool {
            name: "list_projects".to_owned(),
            description: "The projects.".to_owned(),
            input: json!({ "type": "object" }),
        };
        let request = ChatRequest::new(messages, 900)
            .tools(vec![tool])
            .temperature(0.2)
            .schema(json!({ "type": "object" }));
        let written = body(&request, "made-up-model").expect("a body");
        let expected = json!({
            "model": "made-up-model",
            "max_tokens": 900,
            "stream": true,
            "stream_options": { "include_usage": true },
            "temperature": 0.2,
            "messages": [
                { "role": "system", "content": "Answer briefly." },
                { "role": "user", "content": [
                    { "type": "text", "text": "What is on the page?" },
                    { "type": "image_url", "image_url": { "url": "data:image/png;base64,iVBORw0KGgo=" } },
                ] },
                { "role": "assistant", "content": "", "tool_calls": [
                    { "id": "call-1", "type": "function", "function": { "name": "list_projects", "arguments": "{\"limit\":5}" } },
                ] },
                { "role": "tool", "tool_call_id": "call-1", "content": "[]" },
            ],
            "tools": [{ "type": "function", "function": {
                "name": "list_projects", "description": "The projects.", "parameters": { "type": "object" },
            } }],
            "response_format": { "type": "json_schema", "json_schema": { "name": "answer", "schema": { "type": "object" } } },
        });
        assert_eq!(written, expected);
    }

    #[test]
    fn a_result_that_names_no_call_is_refused() {
        let orphan = Message::new(Role::Tool, "[]");
        let request = ChatRequest::new(vec![Message::user("Hi"), orphan], 100);
        let refused = body(&request, "made-up-model").expect_err("refused");
        assert_eq!(refused.person.as_deref(), Some(failure::REJECTED));
    }

    #[test]
    fn a_list_of_models_keeps_what_the_server_says_of_each() {
        let list: ModelList = serde_json::from_value(json!({
            "object": "list",
            "data": [
                { "id": "made-up-model", "object": "model", "name": "Made-up model", "context_length": 200_000 },
                { "id": "made-up-small", "object": "model", "owned_by": "library" },
            ],
        }))
        .expect("a list");
        let models = list.models();
        assert_eq!(models[0].name.as_deref(), Some("Made-up model"));
        assert_eq!(models[0].context_tokens, Some(200_000));
        assert_eq!(
            (models[1].name.as_deref(), models[1].context_tokens),
            (None, None)
        );
    }
}
