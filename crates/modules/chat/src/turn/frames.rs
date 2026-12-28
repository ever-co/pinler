// SPDX-License-Identifier: Apache-2.0
//! The answer stream: one event per frame, as the panel reads them.
//!
//! | Event | Data |
//! |---|---|
//! | `message` | `{message}`: a message as it is stored now: the question, the answer when it begins and when it ends |
//! | `delta` | `{messageId, text}`: words of the answer as the model writes them |
//! | `step` | `{messageId, step}`: a step that begins, ends, or waits for the person's yes |
//! | `error` | `{code, message}`: why the answer could not be written |
//! | `done` | `{}`: the stream ends |

use serde_json::{Value, json};
use tokio::sync::mpsc;
use uuid::Uuid;

use super::part::Step;
use crate::views::ChatMessageView;

/// One frame of the stream.
#[derive(Debug, Clone)]
pub(crate) enum Frame {
    Message(ChatMessageView),
    Delta { message: Uuid, text: String },
    Step { message: Uuid, step: Step },
    Error { code: &'static str, message: String },
    Done,
}

impl Frame {
    /// The name of the event and its data.
    pub(crate) fn event(&self) -> (&'static str, Value) {
        match self {
            Self::Message(message) => ("message", json!({ "message": message })),
            Self::Delta { message, text } => {
                ("delta", json!({ "messageId": message, "text": text }))
            }
            Self::Step { message, step } => ("step", json!({ "messageId": message, "step": step })),
            Self::Error { code, message } => ("error", json!({ "code": code, "message": message })),
            Self::Done => ("done", json!({})),
        }
    }
}

/// Where the frames go. When nobody reads them any more, the answer is still written and kept.
#[derive(Debug, Clone)]
pub(crate) struct Frames(mpsc::Sender<Frame>);

impl Frames {
    /// The sink and the stream it fills.
    pub(crate) fn channel() -> (Self, mpsc::Receiver<Frame>) {
        let (sender, receiver) = mpsc::channel(256);
        (Self(sender), receiver)
    }

    pub(crate) async fn send(&self, frame: Frame) {
        let _gone = self.0.send(frame).await;
    }
}
