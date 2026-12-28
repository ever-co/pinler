// SPDX-License-Identifier: Apache-2.0
//! The seam for answers asked before, `answer.history@1`.
//!
//! Pinler kept answers of answer engines before the module `visibility` existed: the live app's schedules of buyer
//! questions and its answer runs, an export of a self-hosted install, and later the tables of the research core. A
//! source of stored answers pages through the answers of one project by the time they were asked, with a cursor the
//! module keeps, so an import runs again every hour and takes nothing twice.
//!
//! Each answer has the shape of [`EngineAnswer`], the answer of `answer.engine@1`, so the module stores and judges
//! imported and sampled answers the same way.

#[cfg(feature = "testing")]
pub mod testing;

use ever_pinler_answer_engine_api::{EngineAnswer, EngineKind, Market};
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// The most answers one page holds.
pub const LARGEST_PAGE: u32 = 200;

/// One page of the stored answers of a project.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct HistoryPage {
    /// The project, as the source names it.
    pub project: String,
    /// Where the page starts: the `next` of the page before, or nothing for the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// How many answers at most, from 1 to [`LARGEST_PAGE`].
    pub limit: u32,
}

/// How many answers a project has.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct HistoryCount {
    /// The project, as the source names it.
    pub project: String,
    /// Only those asked at this moment or later.
    #[serde(
        default,
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub since: Option<OffsetDateTime>,
}

/// An answer asked before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StoredAnswer {
    /// Its id in the source, the same each time it is read.
    pub source_id: String,
    /// The engine, as the source names it.
    pub engine: String,
    /// What kind of engine it is.
    pub kind: EngineKind,
    /// The question.
    pub prompt: String,
    /// Where it was asked from.
    pub market: Market,
    /// When it was asked.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub asked_at: OffsetDateTime,
    /// When the answer came.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub received_at: OffsetDateTime,
    /// The answer, as the engine gave it.
    pub answer: EngineAnswer,
}

/// A page of stored answers, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StoredAnswers {
    /// The answers, by the time they were asked and then by their id.
    pub answers: Vec<StoredAnswer>,
    /// Where the next page starts, or nothing after the last one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

contract! {
    /// A source of answers asked before, connected by a workspace with a key that can only read.
    ///
    /// Both operations only read, so a repeat does no harm. A cursor the source did not give, or a limit out of range,
    /// is a permanent error for the log.
    pub trait AnswerHistory = "answer.history" @ 1, Connection {
        /// One page of the answers of a project.
        fn list(HistoryPage) -> StoredAnswers as "list", resend Safe;
        /// How many answers the project has.
        fn count(HistoryCount) -> u64 as "count", resend Safe;
    }
}

/// The limit of a page when it is in range, else a permanent error.
pub fn checked_limit(limit: u32) -> Answer<usize> {
    if (1..=LARGEST_PAGE).contains(&limit) {
        return Ok(usize::try_from(limit).unwrap_or(usize::MAX));
    }
    let log = format!("a page holds 1 to {LARGEST_PAGE} answers, not {limit}");
    Err(CallError::permanent("invalid_page", log))
}

/// The answers in the order every source pages them.
pub fn in_order(answers: &mut [StoredAnswer]) {
    answers.sort_by(|one, other| {
        (one.asked_at, &one.source_id).cmp(&(other.asked_at, &other.source_id))
    });
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Failure, Resend};

    use super::*;

    #[test]
    fn reading_stored_answers_may_be_repeated() {
        let operations = <dyn AnswerHistory as Contract>::operations();
        let marks: Vec<(&str, Resend)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend))
            .collect();
        assert_eq!(marks, [("list", Resend::Safe), ("count", Resend::Safe)]);
        let name = <dyn AnswerHistory as Contract>::CONTRACT.to_string();
        assert_eq!(name, "answer.history@1");
    }

    #[test]
    fn a_page_holds_one_to_two_hundred_answers() {
        assert_eq!(checked_limit(1), Ok(1));
        assert_eq!(checked_limit(LARGEST_PAGE), Ok(200));
        for wrong in [0, LARGEST_PAGE + 1] {
            let refused = checked_limit(wrong).expect_err("out of range");
            assert_eq!(refused.kind, Failure::Permanent);
        }
    }
}
