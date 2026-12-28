// SPDX-License-Identifier: Apache-2.0
//! What the operations take and answer.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::tables::kinds::{Author, MessageState, Place};
use crate::tables::{conversation, message, panel};
use crate::turn::Part;

/// The longest question, in characters.
pub(crate) const LONGEST_TEXT: usize = 8_000;

/// The narrowest docked chat, in CSS pixels.
const NARROWEST: i32 = 320;
/// The widest docked chat, in CSS pixels.
const WIDEST: i32 = 640;
/// The step a width moves by, in CSS pixels.
const WIDTH_STEP: i32 = 16;

/// Where a person keeps the chat on the screen. Each value is left out until a choice was made.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schema(as = ChatPanel)]
pub(crate) struct ChatPanelView {
    /// Where it stands.
    #[schema(nullable = false)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) place: Option<Place>,
    /// How wide it is when it stands beside the page, in CSS pixels: 320 to 640 in steps of 16. Another width is
    /// kept at the nearest of these.
    #[schema(nullable = false)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) width: Option<i32>,
}

impl ChatPanelView {
    pub(crate) const fn of(row: &panel::Model) -> Self {
        Self {
            place: row.place,
            width: row.width,
        }
    }

    /// The width at the nearest step inside the bounds.
    pub(crate) fn stepped(self) -> Self {
        let step = |width: i32| {
            let steps = (width.clamp(NARROWEST, WIDEST) - NARROWEST + WIDTH_STEP / 2) / WIDTH_STEP;
            NARROWEST + steps * WIDTH_STEP
        };
        Self {
            place: self.place,
            width: self.width.map(step),
        }
    }
}

/// A conversation to begin.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schema(as = ChatInput)]
pub(crate) struct ChatInput {
    /// What it is about. Without it, the first question names it.
    #[schema(nullable = false, min_length = 1, max_length = 120, extensions(("x-trim" = json!(true))))]
    pub(crate) title: Option<String>,
    /// The project it is begun in.
    #[schema(nullable = false)]
    pub(crate) project_id: Option<Uuid>,
}

/// What the person looked at when they asked: the page hands it over with "Ask about this".
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schema(as = ChatContext)]
pub(crate) struct ChatContext {
    /// The address of the page in the app.
    #[schema(nullable = false, max_length = 300)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) page: Option<String>,
    /// Its title.
    #[schema(nullable = false, max_length = 200)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) title: Option<String>,
    /// What the person chose on it: a row, a chart, a passage.
    #[schema(nullable = false, max_length = 2000)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) about: Option<String>,
}

impl ChatContext {
    /// The same context, each value cut to the length the document gives it.
    pub(crate) fn cut(self) -> Self {
        let cut = |value: Option<String>, longest: usize| {
            value.map(|value| value.chars().take(longest).collect::<String>())
        };
        Self {
            page: cut(self.page, 300),
            title: cut(self.title, 200),
            about: cut(self.about, 2_000),
        }
    }
}

/// A question, or the same question asked again.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schema(as = ChatMessageInput)]
pub(crate) struct ChatMessageInput {
    /// The question. Not with `retry`.
    #[schema(nullable = false, min_length = 1, max_length = 8000)]
    pub(crate) text: Option<String>,
    /// What the person looked at.
    #[schema(nullable = false)]
    pub(crate) context: Option<ChatContext>,
    /// Write the last answer again, in place of the one there.
    #[serde(default)]
    pub(crate) retry: bool,
}

/// Whether a step that waits runs.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schema(as = ChatStepDecision)]
pub(crate) struct ChatStepDecision {
    /// Yes runs it; no skips it, and the model goes on without it.
    pub(crate) run: bool,
}

/// A conversation in a list.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ChatSummary)]
pub(crate) struct ChatSummary {
    id: Uuid,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    project_id: Option<Uuid>,
    /// Whether an answer is being written now.
    writing: bool,
    #[serde(with = "ever_pinler_core::moment")]
    created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    updated_at: OffsetDateTime,
}

impl ChatSummary {
    pub(crate) fn of(row: &conversation::Model, now: OffsetDateTime) -> Self {
        Self {
            id: row.id,
            title: row.title.clone(),
            project_id: row.project_id,
            writing: row.writing_until.is_some_and(|until| until > now),
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

/// A conversation with its messages, the oldest first.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Chat)]
pub(crate) struct ChatView {
    #[serde(flatten)]
    summary: ChatSummary,
    messages: Vec<ChatMessageView>,
}

impl ChatView {
    pub(crate) fn of(
        row: &conversation::Model,
        messages: &[message::Model],
        now: OffsetDateTime,
    ) -> Self {
        Self {
            summary: ChatSummary::of(row, now),
            messages: messages.iter().map(ChatMessageView::of).collect(),
        }
    }
}

/// One message: a question, or an answer with the steps the model took, in order.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ChatMessage)]
pub(crate) struct ChatMessageView {
    id: Uuid,
    author: Author,
    text: String,
    /// An answer in order: its texts and its steps.
    parts: Vec<Part>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    context: Option<ChatContext>,
    state: MessageState,
    /// Why it could not be written.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    failure: Option<String>,
    #[serde(with = "ever_pinler_core::moment")]
    created_at: OffsetDateTime,
}

impl ChatMessageView {
    pub(crate) fn of(row: &message::Model) -> Self {
        let parts = serde_json::from_value(row.parts.clone()).unwrap_or_default();
        let context = row.context.clone().and_then(context_of);
        Self {
            id: row.id,
            author: row.author,
            text: row.text.clone(),
            parts,
            context,
            state: row.state,
            failure: row.failure.clone(),
            created_at: row.created_at,
        }
    }
}

fn context_of(value: Value) -> Option<ChatContext> {
    serde_json::from_value(value).ok()
}

/// The messages a turn wrote, for a caller that does not read the stream.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ChatTurn)]
pub(crate) struct ChatTurnView {
    /// The question, when the turn stored one, then the answer.
    pub(crate) messages: Vec<ChatMessageView>,
}

/// What the chat can do in this workspace.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ChatSetup)]
pub(crate) struct ChatSetupView {
    /// Whether a model is connected. Without one the chat cannot answer.
    pub(crate) model: bool,
    /// The name of the model, where the service says.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub(crate) model_name: Option<String>,
    /// Where the text of a question goes: `this_computer`, `outside` or `hosted_by_ever`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub(crate) goes_to: Option<String>,
    /// How many tools the model may use for this caller.
    pub(crate) tools: usize,
}
