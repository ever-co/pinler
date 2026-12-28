// SPDX-License-Identifier: Apache-2.0
//! A model that answers from a script, and tools that answer what the test says, both keeping what they were asked.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use axum::http::request::Parts;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing, Pieces};
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Principal;
use ever_pinler_http::ApiResult;
use ever_pinler_model_api::{
    Abilities, ChatReply, ChatRequest, DataPolicy, Description, ModelChat, ModelError, ModelInfo,
    Piece, SchemaSupport, ToolCall,
};
use ever_pinler_module_api::{AgentTools, OfferedTool, ToolAnswer};
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::ToolHints;
use serde_json::{Map, Value, json};

fn locked<T>(values: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    values.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the model says next.
#[derive(Debug, Clone)]
pub(super) enum Said {
    Words(&'static str),
    Calls(&'static str, Vec<ToolCall>),
    Refusal(&'static str),
}

/// A model that answers in the order of its script, its words in pieces of one word.
#[derive(Debug, Clone, Default)]
pub(super) struct ScriptedModel {
    script: Arc<Mutex<VecDeque<Said>>>,
    asked: Arc<Mutex<Vec<ChatRequest>>>,
}

impl ScriptedModel {
    pub(super) fn saying(script: Vec<Said>) -> Self {
        Self {
            script: Arc::new(Mutex::new(script.into())),
            asked: Arc::default(),
        }
    }

    /// From now on it answers in the order of this script.
    pub(super) fn now_says(&self, script: Vec<Said>) {
        *locked(&self.script) = script.into();
    }

    pub(super) fn asked(&self) -> Vec<ChatRequest> {
        locked(&self.asked).clone()
    }

    fn next(&self, request: ChatRequest) -> Answer<ChatReply> {
        locked(&self.asked).push(request);
        let next = locked(&self.script).pop_front();
        match next {
            Some(Said::Words(words)) => Ok(ChatReply::text(words)),
            Some(Said::Calls(words, tool_calls)) => Ok(ChatReply {
                tool_calls,
                ..ChatReply::text(words)
            }),
            Some(Said::Refusal(person)) => {
                Err(ModelError::Refused.error("declined").person(person))
            }
            None => Err(ModelError::Unavailable.error("the script ended")),
        }
    }
}

#[async_trait]
impl ModelChat for ScriptedModel {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<Description> {
        let abilities = Abilities {
            schema: SchemaSupport::Native,
            tools: true,
            streaming: true,
            images: false,
        };
        Ok(Description {
            abilities,
            data: DataPolicy::ThisComputer,
            default_model: Some("scripted".to_owned()),
        })
    }

    async fn complete(&self, _: &Call, request: ChatRequest) -> Answer<ChatReply> {
        self.next(request)
    }

    async fn stream(
        &self,
        _: &Call,
        request: ChatRequest,
        pieces: &mut dyn Pieces<Piece>,
    ) -> Answer<ChatReply> {
        let reply = self.next(request)?;
        for word in reply.text.split_inclusive(' ') {
            let piece = Piece {
                text: word.to_owned(),
            };
            pieces.piece(piece).await?;
        }
        Ok(reply)
    }

    async fn models(&self, _: &Call, _: Nothing) -> Answer<Vec<ModelInfo>> {
        Ok(Vec::new())
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }
}

/// A call of the model.
pub(super) fn call(id: &str, tool: &str, input: Value) -> ToolCall {
    ToolCall {
        id: id.to_owned(),
        name: tool.to_owned(),
        input,
    }
}

/// The calls a fake received: the name of the tool and its input.
type Calls = Arc<Mutex<Vec<(String, Map<String, Value>)>>>;

/// Tools that answer what the test set, and keep every call.
#[derive(Debug, Clone, Default)]
pub(super) struct FakeTools {
    offered: Vec<OfferedTool>,
    answers: Arc<Mutex<Vec<(String, ToolAnswer)>>>,
    called: Calls,
}

impl FakeTools {
    /// A tool of a module, with its marks.
    pub(super) fn with(mut self, module: &'static str, name: &str, hints: ToolHints) -> Self {
        self.offered.push(OfferedTool {
            name: name.to_owned(),
            module: ModuleId::from_static(module),
            description: format!("The tool {name}."),
            input: json!({ "type": "object" }),
            hints,
            priced_by: None,
            decision: None,
            change: None,
            outside_text: false,
        });
        self
    }

    fn change(&mut self, tool: &str, change: impl FnOnce(&mut OfferedTool)) {
        let found = self.offered.iter_mut().find(|offered| offered.name == tool);
        change(found.expect("the tool"));
    }

    /// The answers of the tool may hold a text somebody outside wrote.
    pub(super) fn reads_outside(mut self, tool: &str) -> Self {
        self.change(tool, |offered| offered.outside_text = true);
        self
    }

    /// The tool changes this record.
    pub(super) fn changes(mut self, tool: &str, change: Decision) -> Self {
        self.change(tool, |offered| offered.change = Some(change));
        self
    }

    /// The tool cannot do without these inputs.
    pub(super) fn needs(mut self, tool: &str, inputs: &[&str]) -> Self {
        self.change(tool, |offered| offered.input["required"] = json!(inputs));
        self
    }

    /// The tool stands for the word of a person.
    pub(super) fn decided(mut self, tool: &str, decision: Decision) -> Self {
        let found = self.offered.iter_mut().find(|offered| offered.name == tool);
        if let Some(offered) = found {
            offered.decision = Some(decision);
        }
        self
    }

    /// From now on a tool answers this.
    pub(super) fn now_answers(&self, name: &str, value: Value) {
        locked(&self.answers).retain(|(tool, _)| tool != name);
        let _ = self.clone().answers(name, value);
    }

    /// The tool `pricer` says what a call of `tool` costs.
    pub(super) fn priced(mut self, tool: &str, pricer: &str) -> Self {
        let found = self.offered.iter_mut().find(|offered| offered.name == tool);
        if let Some(offered) = found {
            offered.priced_by = Some(pricer.to_owned());
        }
        self
    }

    /// What a tool answers.
    pub(super) fn answers(self, name: &str, value: Value) -> Self {
        let answer = ToolAnswer {
            failed: false,
            text: value.to_string(),
            value: Some(value),
        };
        locked(&self.answers).push((name.to_owned(), answer));
        self
    }

    /// What a tool answers now.
    pub(super) fn answer_of(&self, name: &str) -> Option<Value> {
        let answers = locked(&self.answers);
        let found = answers.iter().find(|(tool, _)| tool == name);
        found.and_then(|(_, answer)| answer.value.clone())
    }

    /// Whether the marks of the tool alone make it wait.
    pub(super) fn asks_first(&self, tool: &str) -> bool {
        let mut offered = self.offered.iter();
        offered.any(|offered| offered.name == tool && offered.asks_first())
    }

    pub(super) fn called(&self) -> Vec<(String, Map<String, Value>)> {
        locked(&self.called).clone()
    }
}

#[async_trait]
impl AgentTools for FakeTools {
    async fn offered(&self, _: &Principal, _: &Parts) -> ApiResult<Vec<OfferedTool>> {
        Ok(self.offered.clone())
    }

    async fn call(
        &self,
        name: &str,
        input: Map<String, Value>,
        _: &Principal,
        _: &Parts,
    ) -> ToolAnswer {
        locked(&self.called).push((name.to_owned(), input));
        let answers = locked(&self.answers);
        let found = answers.iter().find(|(tool, _)| tool == name);
        found.map_or_else(
            || ToolAnswer {
                failed: true,
                text: "No answer was set for this tool.".to_owned(),
                value: None,
            },
            |(_, answer)| answer.clone(),
        )
    }
}
