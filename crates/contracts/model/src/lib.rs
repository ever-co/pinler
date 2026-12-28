// SPDX-License-Identifier: Apache-2.0
//! The seam for language models, `model.chat@1`.
//!
//! One contract serves every caller that asks a model for text: the article writer, the rewrite helper of the free
//! tools, the research chat, the proposed summary of a submission and the drafts of a pitch. Each caller keeps its own
//! settings source and reaches a model through [`ModelClient`], which says the same sentences the old list of writing
//! models said.
//!
//! A provider says what it can do in [`Abilities`] and where the text goes in [`DataPolicy`]. It refuses what it cannot
//! do with [`ModelError::Refused`] before it calls anybody.

mod client;
mod error;
#[cfg(feature = "testing")]
pub mod testing;

use ever_pinler_core::contract;
use ever_pinler_core::contract::Nothing;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use client::{Missing, ModelClient, NOT_CONNECTED, UNKNOWN_MODEL};
pub use error::ModelError;

/// Who said a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The instructions of the caller. A provider whose service takes them apart joins them with a blank line.
    System,
    /// The person, or the caller in the person's place.
    User,
    /// The model, in an earlier turn.
    Assistant,
    /// The result of a tool the model called, in an earlier turn.
    Tool,
}

/// A picture in a message, for a provider that reads pictures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Image {
    /// Its type, such as `image/png`.
    pub media_type: String,
    /// Its bytes in base64.
    pub data: String,
}

/// A tool the model may call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Tool {
    /// Its name, as the model calls it.
    pub name: String,
    /// What it does, for the model.
    pub description: String,
    /// The JSON Schema of what it takes.
    pub input: Value,
}

/// A call of a tool the model asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ToolCall {
    /// What ties the result to the call.
    pub id: String,
    /// The tool.
    pub name: String,
    /// What the model gives the tool.
    pub input: Value,
}

/// One message of a conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Message {
    /// Who said it.
    pub role: Role,
    /// What was said.
    pub content: String,
    /// Pictures that go with it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<Image>,
    /// The tools the model called in this turn, for a message of the model.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    /// The call this message answers, for the result of a tool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers_call: Option<String>,
}

impl Message {
    /// A message with no picture and no tool.
    #[must_use]
    pub fn new(role: Role, content: impl Into<String>) -> Self {
        Self {
            role,
            content: content.into(),
            images: Vec::new(),
            tool_calls: Vec::new(),
            answers_call: None,
        }
    }

    /// The instructions of the caller.
    #[must_use]
    pub fn system(content: impl Into<String>) -> Self {
        Self::new(Role::System, content)
    }

    /// What the person asks.
    #[must_use]
    pub fn user(content: impl Into<String>) -> Self {
        Self::new(Role::User, content)
    }

    /// The same message with a picture.
    #[must_use]
    pub fn image(mut self, image: Image) -> Self {
        self.images.push(image);
        self
    }
}

/// What a caller asks. The time it may take is the deadline of the call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ChatRequest {
    /// The model, when the caller chooses it. Without it, the model of the settings, or the provider's own default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The conversation, in order.
    pub messages: Vec<Message>,
    /// The most tokens the answer may have.
    pub max_tokens: u32,
    /// The JSON Schema of the one object the answer must be. Every object in it sets `additionalProperties` to false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<Value>,
    /// The tools the model may call.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<Tool>,
    /// How freely the model chooses its words, from 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
}

impl ChatRequest {
    /// A request for at most `max_tokens`, with the provider's own model and temperature.
    #[must_use]
    pub const fn new(messages: Vec<Message>, max_tokens: u32) -> Self {
        Self {
            model: None,
            messages,
            max_tokens,
            schema: None,
            tools: Vec::new(),
            temperature: None,
        }
    }

    /// The same request for one model.
    #[must_use]
    pub fn model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    /// The same request with the schema the answer must follow.
    #[must_use]
    pub fn schema(mut self, schema: Value) -> Self {
        self.schema = Some(schema);
        self
    }

    /// The same request with tools.
    #[must_use]
    pub fn tools(mut self, tools: Vec<Tool>) -> Self {
        self.tools = tools;
        self
    }

    /// The same request with a temperature.
    #[must_use]
    pub const fn temperature(mut self, temperature: f64) -> Self {
        self.temperature = Some(temperature);
        self
    }

    /// Whether a message carries a picture.
    #[must_use]
    pub fn has_images(&self) -> bool {
        self.messages
            .iter()
            .any(|message| !message.images.is_empty())
    }
}

/// Why the model stopped.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Stop {
    /// It said all it had to say.
    #[default]
    Finished,
    /// It reached the most tokens of the request.
    TokenLimit,
    /// It waits for the results of the tools it called.
    ToolCalls,
    /// The service gave another reason, or none.
    Other,
}

/// What the model answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ChatReply {
    /// The text, every text part joined.
    pub text: String,
    /// The tools it called.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCall>,
    /// The model the service says answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The tokens of the request, where the service says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u64>,
    /// The tokens of the answer, where the service says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
    /// Why it stopped.
    #[serde(default)]
    pub stop: Stop,
}

impl ChatReply {
    /// A finished answer of this text, with nothing else said.
    #[must_use]
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tool_calls: Vec::new(),
            model: None,
            input_tokens: None,
            output_tokens: None,
            stop: Stop::Finished,
        }
    }
}

/// A piece of the text of an answer, as it comes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Piece {
    /// The text since the piece before.
    pub text: String,
}

/// How far a provider makes the answer follow a schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SchemaSupport {
    /// The service holds the answer to the schema.
    Native,
    /// The service answers in JSON, and only the caller checks the schema.
    PlainJson,
    /// The service answers text. The caller reads it, as the rewrite helper reads one idea per line.
    None,
}

/// What a provider can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Abilities {
    /// How far it follows a schema.
    pub schema: SchemaSupport,
    /// Whether it lets the model call tools. Without it, a request with tools is refused.
    pub tools: bool,
    /// Whether `stream` sends pieces. Without it, `stream` sends only the final answer.
    pub streaming: bool,
    /// Whether it reads pictures. Without it, a request with a picture is refused.
    pub images: bool,
}

/// Where the text of a request goes. Task settings show it beside the model.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "goes_to", rename_all = "snake_case")]
pub enum DataPolicy {
    /// A model on this computer: the text does not leave it.
    ThisComputer,
    /// A service outside, by its name.
    Outside {
        /// The name of the service.
        provider: String,
    },
    /// A model Ever hosts.
    HostedByEver,
}

/// What a provider says about itself. It asks nobody, and the answer changes only with its settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Description {
    /// What it can do.
    pub abilities: Abilities,
    /// Where the text goes.
    pub data: DataPolicy,
    /// The model it uses when neither the request nor the settings name one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
}

/// A model a service offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ModelInfo {
    /// What a request names it by.
    pub id: String,
    /// How the service calls it, when that differs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// How many tokens a request and its answer may have together, where the service says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_tokens: Option<u64>,
}

contract! {
    /// A language model service, connected by a workspace with its own key, or by the operator for the installation.
    ///
    /// Errors are those of [`ModelError`]. A model's own sentence for a person may travel with any of them, because the
    /// old writers showed it as it was.
    pub trait ModelChat = "model.chat" @ 1, Connection {
        /// What it can do and where the text goes.
        fn describe(Nothing) -> Description as "describe", resend Safe;
        /// One answer. A repeat could be paid twice, so a lost answer is never asked again.
        fn complete(ChatRequest) -> ChatReply as "complete", resend Never;
        /// The same answer, its text in pieces as it comes, then the whole of it. A provider that cannot stream sends no
        /// piece.
        fn stream(ChatRequest) -> ChatReply as "stream", resend Never, pieces Piece;
        /// The models the service offers.
        fn models(Nothing) -> Vec<ModelInfo> as "models", resend Safe;
        /// Whether the settings are enough, for a provider whose manifest says that it answers this itself. Every other
        /// provider answers yes, and the host decides from the credentials alone. It calls nobody.
        fn configured(Nothing) -> bool as "configured", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use serde_json::json;

    use super::*;

    #[test]
    fn an_answer_that_could_be_paid_twice_is_never_asked_again() {
        let operations = <dyn ModelChat as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.pieces))
            .collect();
        let expected = [
            ("describe", Resend::Safe, false),
            ("complete", Resend::Never, false),
            ("stream", Resend::Never, true),
            ("models", Resend::Safe, false),
            ("configured", Resend::Safe, false),
        ];
        assert_eq!(marks, expected);
        assert_eq!(
            <dyn ModelChat as Contract>::CONTRACT.to_string(),
            "model.chat@1"
        );
    }

    #[test]
    fn a_request_and_an_answer_leave_out_what_they_do_not_say() {
        let request = ChatRequest::new(
            vec![Message::system("Write."), Message::user("A salon.")],
            700,
        )
        .temperature(0.7);
        let written = serde_json::to_value(&request).expect("JSON");
        let expected = json!({
            "messages": [{ "role": "system", "content": "Write." }, { "role": "user", "content": "A salon." }],
            "max_tokens": 700,
            "temperature": 0.7,
        });
        assert_eq!(written, expected);
        let reply: ChatReply = serde_json::from_value(json!({ "text": "Hi" })).expect("an answer");
        assert_eq!(reply, ChatReply::text("Hi"));
    }

    #[test]
    fn where_the_text_goes_is_said_in_one_member() {
        let outside = DataPolicy::Outside {
            provider: "Example Models".to_owned(),
        };
        let written = serde_json::to_value(outside).expect("JSON");
        assert_eq!(
            written,
            json!({ "goes_to": "outside", "provider": "Example Models" })
        );
        let here = serde_json::to_value(DataPolicy::ThisComputer).expect("JSON");
        assert_eq!(here, json!({ "goes_to": "this_computer" }));
    }
}
