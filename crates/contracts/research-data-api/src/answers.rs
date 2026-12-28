// SPDX-License-Identifier: Apache-2.0
//! Every stored answer once, in the order stored, for a module that keeps its own copy of them.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::ids::RunId;

/// The most answers one page holds.
pub const LARGEST_ANSWER_PAGE: u32 = 200;

/// The answers stored after a cursor.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct AnswersAfterAsked {
    /// The project.
    pub project: ProjectId,
    /// Where to go on from: the `cursor` of an earlier page. Nothing for the first answer ever stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// How many at most, 1 to [`LARGEST_ANSWER_PAGE`].
    pub limit: u32,
}

impl AnswersAfterAsked {
    /// The limit when it is in range, else a permanent error for the log.
    pub fn checked_limit(&self) -> Answer<usize> {
        if (1..=LARGEST_ANSWER_PAGE).contains(&self.limit) {
            return Ok(usize::try_from(self.limit).unwrap_or(usize::MAX));
        }
        let log = format!(
            "a page holds 1 to {LARGEST_ANSWER_PAGE} answers, not {}",
            self.limit
        );
        Err(CallError::permanent("out_of_range", log))
    }
}

/// The error for a cursor this service did not give.
#[must_use]
pub fn unknown_cursor() -> CallError {
    CallError::permanent("invalid_cursor", "a cursor this service did not give")
}

/// Where the time of capture of an answer comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CapturedBy {
    /// The supplier said when the engine answered.
    Supplier,
    /// The supplier did not say it: the time of the run.
    Run,
}

/// A link that belongs to one answer.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct AnswerLink {
    /// The address, as the supplier gave it.
    pub url: String,
    /// Its title, where the supplier gave one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The position of its finding in the run.
    pub position: u32,
}

/// One stored answer of an engine, or the record that it returned none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StoredAnswer {
    /// The run that holds it.
    pub run: RunId,
    /// The position of its finding in the run. With the run, it names the answer for good.
    pub position: u32,
    /// The supplier.
    pub provider: String,
    /// The series of the run.
    pub series: String,
    /// The engine returned an answer. Without one, `text` is nothing.
    pub returned: bool,
    /// The text of the answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The question it answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// The engine, as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// How the supplier asked it, such as `model-api`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// The model that answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The country it was asked from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub market: Option<String>,
    /// The language it was asked in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Its links, in the order of their findings.
    pub links: Vec<AnswerLink>,
    /// The web searches the engine ran for it, in order. Nothing when the supplier recorded none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub searches: Option<Vec<String>>,
    /// When the engine answered.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub captured_at: OffsetDateTime,
    /// Where that time comes from.
    pub captured_by: CapturedBy,
    /// When its run was completed and the answer stored.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub stored_at: OffsetDateTime,
}

/// A page of stored answers, in the order stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AnswersPage {
    /// The answers.
    pub answers: Vec<StoredAnswer>,
    /// Where the next page starts. Asked again later, it gives the answers stored since.
    pub cursor: String,
    /// More answers are stored already after this page.
    pub more: bool,
}
