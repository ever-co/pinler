// SPDX-License-Identifier: Apache-2.0
//! The last write of a pitch that a model was asked for. It waits, runs once and ends: nobody knows what an unfinished one
//! cost, so it is never run again by itself.

use ever_pinler_model_api::ChatReply;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::kinds::WriteState;

/// One write, as the pitch keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Writing {
    pub(crate) state: WriteState,
    /// The writing model of the workspace that was asked.
    pub(crate) writer_id: String,
    /// The revision of the pitch when the model was asked. What it writes is kept only for that one.
    pub(crate) revision: Option<i32>,
    /// Why it ended without a text.
    pub(crate) error: Option<String>,
    #[serde(flatten)]
    pub(crate) used: Used,
    #[serde(with = "ever_pinler_core::moment")]
    pub(crate) requested_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment::option")]
    pub(crate) started_at: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment::option")]
    pub(crate) finished_at: Option<OffsetDateTime>,
}

/// What an answer of the model used, as far as its service says.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Used {
    pub(crate) model: Option<String>,
    pub(crate) input_tokens: Option<u64>,
    pub(crate) output_tokens: Option<u64>,
}

impl From<&ChatReply> for Used {
    fn from(reply: &ChatReply) -> Self {
        Self {
            model: reply.model.clone(),
            input_tokens: reply.input_tokens,
            output_tokens: reply.output_tokens,
        }
    }
}

impl Writing {
    /// A write that waits for its turn.
    pub(crate) fn asked(writer_id: String, now: OffsetDateTime) -> Self {
        Self {
            state: WriteState::Queued,
            writer_id,
            revision: None,
            error: None,
            used: Used::default(),
            requested_at: now,
            started_at: None,
            finished_at: None,
        }
    }

    /// Nothing was asked yet, so nothing was spent.
    pub(crate) fn is_waiting(&self) -> bool {
        self.state == WriteState::Queued
    }

    /// It waits or runs, so another request changes nothing.
    pub(crate) fn is_busy(&self) -> bool {
        matches!(self.state, WriteState::Queued | WriteState::Running)
    }

    /// The model is asked now, for a pitch at this revision.
    pub(crate) fn started(self, revision: i32, now: OffsetDateTime) -> Self {
        Self {
            state: WriteState::Running,
            revision: Some(revision),
            started_at: Some(now),
            ..self
        }
    }

    /// The text of the model is kept.
    pub(crate) fn done(self, used: Used, now: OffsetDateTime) -> Self {
        Self {
            state: WriteState::Done,
            used,
            finished_at: Some(now),
            ..self
        }
    }

    /// It ended without a text, with the sentence a person reads and what the model used before.
    pub(crate) fn failed(self, why: &str, used: Used, now: OffsetDateTime) -> Self {
        Self {
            state: WriteState::Failed,
            error: Some(why.to_owned()),
            used,
            finished_at: Some(now),
            ..self
        }
    }
}
