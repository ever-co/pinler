// SPDX-License-Identifier: Apache-2.0
//! One answer of the chat: the model reads the conversation, calls the tools the person may use, and writes.
//!
//! A round asks the model once, its words streamed as they come. When it calls tools, each call becomes a step: a tool
//! that only reads or changes something inside Pinler runs at once, with the person's own rights; one that stands for the
//! person's word, may cost money or changes what cannot be brought back waits for their yes, and the answer waits with
//! it. Once a text from outside stands in the conversation, every change waits. The next round reads the results. The
//! last round offers no tool, so the model has to answer.
//!
//! The answer is kept after every round, so a person who reloads sees where it stands, and it is written to the end when
//! nobody reads the stream any more. One answer is written at a time per conversation; a stop asked for in between ends
//! it at the next piece.

mod addresses;
mod decision;
pub(crate) mod frames;
mod gate;
pub(crate) mod part;
pub(crate) mod prompt;
mod values;

use std::sync::Arc;
use std::time::Instant;

use axum::http::request::Parts;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::DbErr;
use ever_pinler_model_api::{ChatRequest, Message, ModelClient, Piece, Tool, ToolCall};
use ever_pinler_module_api::{AgentTools, ModuleContext, OfferedTool, ToolAnswer};
use serde_json::{Map, Value};
use time::Duration;
use uuid::Uuid;

use self::frames::{Frame, Frames};
use self::gate::Why;
pub(crate) use self::part::Part;
use self::part::{LONGEST_RESULT, Step, StepState, append_text, cut, step_mut, text_of, waits};
use self::prompt::{Situation, conversation, instructions};
use crate::links::links_of;
use crate::store;
use crate::tables::kinds::MessageState;
use crate::tables::{conversation, message};
use crate::views::ChatMessageView;

/// The most rounds with tools before the model must answer.
const MOST_ROUNDS: usize = 8;
/// The most calls the model may make in one round; the rest are left out.
const MOST_CALLS: usize = 6;
/// The most tokens of one answer of the model, with room for a model that thinks before it answers: the thinking
/// counts against the same limit.
const MOST_TOKENS: u32 = 8_000;
/// How long one call of the model may take.
const MODEL_WAIT: Duration = Duration::seconds(120);
/// How long the right to write lasts until it is kept again: a server that stopped lets it lapse.
pub(crate) const WRITING_LEASE: Duration = Duration::minutes(5);
/// How often the stream of the model looks whether somebody asked to stop.
const STOP_LOOK: std::time::Duration = std::time::Duration::from_secs(1);
/// What a person reads when the model could not answer and said nothing better.
const MODEL_FAILED: &str = "The model could not answer. Try again in a moment.";
/// What a person reads when the answer could not be kept.
const NOT_KEPT: &str = "The answer could not be kept. Try again in a moment.";
/// The module whose tools the model is never given: a chat does not write to itself.
const THIS_MODULE: &str = "chat";

/// How a turn ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ended {
    /// The model said all it had to say.
    Finished,
    /// A step waits for the person.
    Waits,
    /// The person asked it to stop.
    Stopped,
    /// It could not go on; the sentence says why.
    Failed(String),
}

/// What a round leads to.
enum Next {
    Again,
    End(Ended),
}

/// Everything one answer works with.
pub(crate) struct Turn {
    pub(crate) cx: ModuleContext,
    pub(crate) caller: Principal,
    /// The request that drives this turn: its credential goes on to every tool.
    pub(crate) sent: Parts,
    pub(crate) model: ModelClient,
    pub(crate) tools: Option<Arc<dyn AgentTools>>,
    /// The tools the model is given, without those of the chat itself.
    pub(crate) offered: Vec<OfferedTool>,
    pub(crate) conversation: conversation::Model,
    /// The messages before the answer.
    pub(crate) earlier: Vec<message::Model>,
    pub(crate) answer: message::Model,
    pub(crate) frames: Frames,
}

impl Turn {
    fn scope(&self) -> TenantScope {
        TenantScope::of(&self.caller)
    }

    fn parts(&self) -> Vec<Part> {
        serde_json::from_value(self.answer.parts.clone()).unwrap_or_default()
    }

    fn set_parts(&mut self, parts: &[Part]) {
        self.answer.text = text_of(parts);
        self.answer.parts =
            serde_json::to_value(parts).unwrap_or_else(|_| Value::Array(Vec::new()));
    }

    /// Writes rounds until the model answers, a step waits, the person stops it or it fails, then keeps the answer.
    pub(crate) async fn run(mut self) {
        let ended = self.rounds().await;
        self.finish(ended).await;
    }

    /// The person said yes or no to a step that waited. When no other step waits, the answer goes on.
    pub(crate) async fn decide(mut self, step: Uuid, run: bool) {
        let mut parts = self.parts();
        let Some(waiting) = step_mut(&mut parts, step).cloned() else {
            return self.finish(Ended::Waits).await;
        };
        let decided = if run {
            self.run_as_shown(waiting).await
        } else {
            Step {
                state: StepState::Skipped,
                ..waiting
            }
        };
        if let Some(kept) = step_mut(&mut parts, step) {
            *kept = decided.clone();
        }
        self.set_parts(&parts);
        self.send_step(decided).await;
        if waits(&parts) {
            return self.finish(Ended::Waits).await;
        }
        self.answer.state = MessageState::Writing;
        if let Err(error) = self.save().await {
            return self.finish(failed_to_keep(&error)).await;
        }
        self.frames
            .send(Frame::Message(ChatMessageView::of(&self.answer)))
            .await;
        self.run().await;
    }

    async fn rounds(&mut self) -> Ended {
        for round in 0..=MOST_ROUNDS {
            let last = round == MOST_ROUNDS;
            match self.round(last).await {
                Next::Again => {}
                Next::End(ended) => return ended,
            }
        }
        Ended::Finished
    }

    /// Asks the model once, then runs the steps it asked for.
    async fn round(&mut self, last: bool) -> Next {
        match self.stop_asked().await {
            Ok(false) => {}
            Ok(true) => return Next::End(Ended::Stopped),
            Err(error) => return Next::End(failed_to_keep(&error)),
        }
        let reply = match self.ask(last).await {
            Ok(Some(reply)) => reply,
            Ok(None) => return Next::End(Ended::Stopped),
            Err(sentence) => return Next::End(Ended::Failed(sentence)),
        };
        if reply.tool_calls.is_empty() {
            return Next::End(Ended::Finished);
        }
        for call in reply.tool_calls.into_iter().take(MOST_CALLS) {
            self.take_step(call).await;
        }
        if let Err(error) = self.save().await {
            return Next::End(failed_to_keep(&error));
        }
        if waits(&self.parts()) {
            return Next::End(Ended::Waits);
        }
        Next::Again
    }

    /// The model's answer to the conversation so far, its words already in the answer. None when the person stopped it.
    async fn ask(&mut self, last: bool) -> Result<Option<Asked>, String> {
        let situation = Situation {
            workspace: self.caller.workspace.name.as_str().to_owned(),
            project: self.conversation.project_id,
            visitor: matches!(
                self.caller.caller,
                ever_pinler_core::principal::Caller::Visitor { .. }
            ),
            today: self.cx.now(),
        };
        let mut messages = vec![Message::system(instructions(&situation))];
        messages.extend(conversation(&self.earlier, &self.parts()));
        let mut request = ChatRequest::new(messages, MOST_TOKENS);
        if !last {
            request = request.tools(self.offered.iter().map(tool_of).collect());
        }
        let mut call = self.cx.call(&self.caller.workspace);
        call.deadline = self.cx.now() + MODEL_WAIT;
        let mut sink = Words::new(self);
        let reply = self.model.stream(&call, request, &mut sink).await;
        let (written, stopped) = (sink.written, sink.stopped);
        let mut parts = self.parts();
        let reply = match reply {
            Ok(reply) => reply,
            Err(_) if stopped => {
                append_text(&mut parts, &written);
                self.set_parts(&parts);
                return Ok(None);
            }
            Err(error) => {
                append_text(&mut parts, &written);
                self.set_parts(&parts);
                return Err(sentence_of(&error));
            }
        };
        if written.is_empty() && !reply.text.is_empty() {
            self.send_words(&reply.text).await;
        }
        let words = if written.is_empty() {
            reply.text.clone()
        } else {
            written
        };
        append_text(&mut parts, &words);
        self.set_parts(&parts);
        self.count(reply.input_tokens, reply.output_tokens);
        Ok(Some(Asked {
            tool_calls: reply.tool_calls,
        }))
    }

    fn count(&mut self, input: Option<u64>, output: Option<u64>) {
        let add = |kept: Option<i64>, more: Option<u64>| match (kept, more) {
            (kept, None) => kept,
            (kept, Some(more)) => Some(kept.unwrap_or(0) + i64::try_from(more).unwrap_or(i64::MAX)),
        };
        self.answer.input_tokens = add(self.answer.input_tokens, input);
        self.answer.output_tokens = add(self.answer.output_tokens, output);
    }

    /// One call of the model: a step that runs now, or that waits for the person.
    async fn take_step(&mut self, call: ToolCall) {
        let tool = self
            .offered
            .iter()
            .find(|tool| tool.name == call.name)
            .cloned();
        let mut step = Step {
            id: self.cx.ids().next(),
            call: call.id,
            tool: call.name,
            module: tool.as_ref().map(|tool| tool.module.as_str().to_owned()),
            input: call.input,
            state: StepState::Running,
            result: None,
            links: Vec::new(),
            price: None,
            decision: None,
        };
        let Some(tool) = tool else {
            step.state = StepState::Failed;
            step.result = Some("There is no tool of this name for this person here.".to_owned());
            return self.add_step(step).await;
        };
        if let Some(why) = self.why_it_waits(&step, &tool) {
            if matches!(why, Why::PersonsWord | Why::OutsideText) {
                let named = (step.tool.as_str(), step.module.as_deref());
                step.links = links_of(named, &step.input, None, self.conversation.project_id);
            }
            step.decision = match self.shown_before(&step, &tool, why).await {
                Ok(decision) => decision,
                Err(why) => return self.add_step(failed_step(step, why)).await,
            };
            step.state = StepState::Waiting;
            step.price = self.price_of(&step, &tool).await;
            return self.add_step(step).await;
        }
        self.add_step(step.clone()).await;
        let ran = self.run_step(step).await;
        let mut parts = self.parts();
        if let Some(kept) = step_mut(&mut parts, ran.id) {
            *kept = ran.clone();
        }
        self.set_parts(&parts);
        self.send_step(ran).await;
    }

    async fn add_step(&mut self, step: Step) {
        let mut parts = self.parts();
        parts.push(Part::Step(step.clone()));
        self.set_parts(&parts);
        self.send_step(step).await;
    }

    /// Calls the tool of a step with the credential of the request, and keeps what it answered.
    async fn run_step(&self, step: Step) -> Step {
        let input = match &step.input {
            Value::Object(input) => input.clone(),
            Value::Null => Map::new(),
            _ => {
                let why = "The input of a tool is one object.".to_owned();
                return failed_step(step, why);
            }
        };
        let answer = self.call_tool(&step.tool, input).await;
        let project = self.conversation.project_id;
        let links = if answer.failed {
            Vec::new()
        } else {
            let named = (step.tool.as_str(), step.module.as_deref());
            links_of(named, &step.input, answer.value.as_ref(), project)
        };
        let state = if answer.failed {
            StepState::Failed
        } else {
            StepState::Done
        };
        Step {
            state,
            result: Some(cut(&answer.text, LONGEST_RESULT)),
            links,
            ..step
        }
    }

    async fn call_tool(&self, name: &str, input: Map<String, Value>) -> ToolAnswer {
        let Some(tools) = &self.tools else {
            return ToolAnswer {
                failed: true,
                text: "The tools of this server are not there.".to_owned(),
                value: None,
            };
        };
        tools.call(name, input, &self.caller, &self.sent).await
    }

    /// What a step costs, from the tool its module names to price it, given the input that tool takes.
    async fn price_of(&self, step: &Step, tool: &OfferedTool) -> Option<String> {
        let pricer = tool.priced_by.as_deref()?;
        let pricer = self.offered.iter().find(|offered| offered.name == pricer)?;
        let input = taken_by(pricer, step.input.as_object()?);
        let answer = self.call_tool(&pricer.name, input).await;
        answer.value.as_ref().and_then(price_words)
    }

    async fn stop_asked(&self) -> Result<bool, DbErr> {
        let txn = self.cx.txn(&self.scope()).await?;
        let asked = store::stop_asked(&txn, self.conversation.id).await?;
        txn.commit().await?;
        Ok(asked)
    }

    /// Keeps the answer as it stands, and the right to write a while longer.
    async fn save(&self) -> Result<(), DbErr> {
        let txn = self.cx.txn(&self.scope()).await?;
        store::save_message(&txn, self.answer.clone()).await?;
        let until = self.cx.now() + WRITING_LEASE;
        store::keep_writing(&txn, self.conversation.id, until).await?;
        txn.commit().await
    }

    async fn finish(mut self, ended: Ended) {
        let (state, failure) = match ended {
            Ended::Finished => (MessageState::Done, None),
            Ended::Waits => (MessageState::Waiting, None),
            Ended::Stopped => (MessageState::Stopped, None),
            Ended::Failed(sentence) => (MessageState::Failed, Some(sentence)),
        };
        self.answer.state = state;
        self.answer.failure = failure.clone();
        let kept = self.keep_and_release().await;
        if let Err(error) = &kept {
            tracing::error!(%error, "an answer of the chat could not be kept");
        }
        if let Some(sentence) = failure.or_else(|| kept.err().map(|_| NOT_KEPT.to_owned())) {
            let code = "answer_failed";
            self.frames
                .send(Frame::Error {
                    code,
                    message: sentence,
                })
                .await;
        }
        let view = ChatMessageView::of(&self.answer);
        self.frames.send(Frame::Message(view)).await;
        self.frames.send(Frame::Done).await;
    }

    async fn keep_and_release(&self) -> Result<(), DbErr> {
        let txn = self.cx.txn(&self.scope()).await?;
        store::save_message(&txn, self.answer.clone()).await?;
        store::end_writing(&txn, self.conversation.id, self.cx.now()).await?;
        txn.commit().await
    }

    async fn send_words(&self, text: &str) {
        let message = self.answer.id;
        let text = text.to_owned();
        self.frames.send(Frame::Delta { message, text }).await;
    }

    async fn send_step(&self, step: Step) {
        let message = self.answer.id;
        self.frames.send(Frame::Step { message, step }).await;
    }
}

/// What a round of the model asked for beyond its words.
struct Asked {
    tool_calls: Vec<ToolCall>,
}

/// The words of a stream: passed on as they come, and kept. Every second it looks whether somebody asked to stop.
struct Words<'a> {
    turn: &'a Turn,
    written: String,
    looked: Instant,
    stopped: bool,
}

impl<'a> Words<'a> {
    fn new(turn: &'a Turn) -> Self {
        Self {
            turn,
            written: String::new(),
            looked: Instant::now(),
            stopped: false,
        }
    }
}

#[async_trait]
impl ever_pinler_core::contract::Pieces<Piece> for Words<'_> {
    async fn piece(&mut self, piece: Piece) -> Answer<()> {
        self.written.push_str(&piece.text);
        self.turn.send_words(&piece.text).await;
        if self.looked.elapsed() < STOP_LOOK {
            return Ok(());
        }
        self.looked = Instant::now();
        if self.turn.stop_asked().await.unwrap_or(false) {
            self.stopped = true;
            return Err(CallError::permanent(
                "stopped",
                "the person stopped the answer",
            ));
        }
        Ok(())
    }
}

/// A tool as the model reads it.
fn tool_of(tool: &OfferedTool) -> Tool {
    Tool {
        name: tool.name.clone(),
        description: tool.description.clone(),
        input: tool.input.clone(),
    }
}

/// The tools the model is given: every tool this person may use, but those of the chat.
pub(crate) fn given(offered: Vec<OfferedTool>) -> Vec<OfferedTool> {
    let others = offered.into_iter();
    others
        .filter(|tool| tool.module.as_str() != THIS_MODULE)
        .collect()
}

fn failed_step(step: Step, why: String) -> Step {
    Step {
        state: StepState::Failed,
        result: Some(why),
        ..step
    }
}

fn sentence_of(error: &CallError) -> String {
    error
        .person
        .clone()
        .unwrap_or_else(|| MODEL_FAILED.to_owned())
}

fn failed_to_keep(error: &DbErr) -> Ended {
    tracing::error!(%error, "an answer of the chat could not be kept");
    Ended::Failed(NOT_KEPT.to_owned())
}

/// The members of an input that a tool takes, by the properties of its schema; all of them when it names none.
fn taken_by(tool: &OfferedTool, input: &Map<String, Value>) -> Map<String, Value> {
    let Some(properties) = tool.input.get("properties").and_then(Value::as_object) else {
        return input.clone();
    };
    let taken = input
        .iter()
        .filter(|(name, _)| properties.contains_key(*name));
    taken
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

/// The price of a run in words: in dollars where the answer says, else in what the service counts.
fn price_words(priced: &Value) -> Option<String> {
    if let Some(usd) = priced.get("mostUsd").and_then(Value::as_f64) {
        return Some(format!("At most ${usd:.2}"));
    }
    if let Some(micros) = priced.get("totalMicros").and_then(Value::as_u64) {
        let cents = micros.saturating_add(5_000) / 10_000;
        return Some(format!("${}.{:02}", cents / 100, cents % 100));
    }
    let amounts = priced.get("most")?.as_array()?;
    let words: Vec<String> = amounts
        .iter()
        .filter_map(|amount| {
            let count = amount.get("amount")?;
            let unit = amount.get("unit")?.as_str()?;
            Some(format!("{count} {unit}"))
        })
        .collect();
    if words.is_empty() {
        return Some("Free".to_owned());
    }
    Some(format!("At most {}", words.join(", ")))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_price_is_said_in_dollars_or_in_what_the_service_counts() {
        let usd = json!({ "mostUsd": 0.5, "most": [] });
        assert_eq!(price_words(&usd).as_deref(), Some("At most $0.50"));
        let counted = json!({ "mostUsd": null, "most": [{ "amount": 3, "unit": "credits" }] });
        assert_eq!(price_words(&counted).as_deref(), Some("At most 3 credits"));
        let free = json!({ "most": [] });
        assert_eq!(price_words(&free).as_deref(), Some("Free"));
        let total = json!({ "totalMicros": 124_999, "judgeMicros": 2_000 });
        assert_eq!(price_words(&total).as_deref(), Some("$0.12"));
    }

    #[test]
    fn a_pricer_gets_only_the_input_it_takes() {
        let pricer = OfferedTool {
            name: "price_visibility_run".to_owned(),
            module: ever_pinler_core::name::ModuleId::from_static("visibility"),
            description: "Prices a run.".to_owned(),
            input: json!({ "type": "object", "properties": { "projectId": {}, "promptId": {} } }),
            hints: ever_pinler_plugin_api::tool::ToolHints::reads(),
            priced_by: None,
            decision: None,
            change: None,
            outside_text: false,
        };
        let run = json!({ "projectId": "p", "promptId": "q", "priceMicros": 9 });
        let run = run.as_object().cloned().unwrap_or_default();
        let taken = Value::Object(taken_by(&pricer, &run));
        assert_eq!(taken, json!({ "projectId": "p", "promptId": "q" }));
        let open = OfferedTool {
            input: json!({ "type": "object" }),
            ..pricer
        };
        assert_eq!(Value::Object(taken_by(&open, &run)), Value::Object(run));
    }
}
