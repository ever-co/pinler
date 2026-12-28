// SPDX-License-Identifier: Apache-2.0
//! What the research chat shows of a project: its figures, runs, actions, watches and briefs.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_data_api::{ActionId, BriefId, CapturedBy, Priority, RunId, WatchId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// The most days of figures.
pub const LONGEST_FIGURE_DAYS: u32 = 365;

/// The most items of a list the chat shows.
pub const LARGEST_LIST: u32 = 50;

/// The figures of the last days of a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct FiguresAsked {
    /// The project.
    pub project: ProjectId,
    /// The last this many days up to now, 1 to [`LONGEST_FIGURE_DAYS`].
    pub days: u32,
}

impl FiguresAsked {
    /// Refuses days out of range, for the log.
    pub fn check(self) -> Answer<()> {
        if (1..=LONGEST_FIGURE_DAYS).contains(&self.days) {
            return Ok(());
        }
        let log = format!("figures of {} days", self.days);
        Err(CallError::permanent("out_of_range", log))
    }
}

/// How many runs stand in each state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct RunCounts {
    /// Waiting.
    pub queued: u64,
    /// Asking the supplier.
    pub running: u64,
    /// Done.
    pub completed: u64,
    /// Ended without findings.
    pub failed: u64,
}

/// What first captures of answers said of the brand, per supplier, engine and method.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct AnswerCoverage {
    /// The supplier.
    pub provider: String,
    /// The engine, or nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// The method, or nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// Answers returned.
    pub samples: u64,
    /// Checks that returned no answer.
    pub no_answer: u64,
    /// Answers where it is known whether the brand was named.
    pub mention_known: u64,
    /// Answers that named it.
    pub mentioned: u64,
    /// Answers where it is known whether an own page was cited.
    pub citation_known: u64,
    /// Answers that cited one.
    pub cited: u64,
}

/// What a rank finding showed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RankStatus {
    /// The site has a place.
    Ranked,
    /// The site was listed without a place.
    FoundWithoutPosition,
    /// The site was not among the results the supplier read.
    OutsideObserved,
    /// No result came back.
    EmptyResults,
    /// Part of the results came back.
    PartialResults,
    /// Nothing can be said.
    Unknown,
}

/// The finding behind a rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct RankSample {
    /// The run.
    pub run: RunId,
    /// The position of the finding in the run.
    pub position: u32,
    /// When it was captured.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub observed_at: OffsetDateTime,
    /// Where that time comes from.
    pub date_source: CapturedBy,
    /// How many results the supplier read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returned: Option<u64>,
    /// What it showed.
    pub status: RankStatus,
}

/// The rank of a keyword over the days of the figures.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct RankLine {
    /// The supplier.
    pub provider: String,
    /// The series.
    pub series: String,
    /// The keyword.
    pub keyword: String,
    /// First captures of it.
    pub samples: u64,
    /// Those with a place.
    pub ranked_samples: u64,
    /// The best place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub best_position: Option<u32>,
    /// The place of the newest capture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_position: Option<u32>,
    /// The newest finding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_evidence: Option<RankSample>,
}

/// The figures the chat speaks of.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Figures {
    /// Over how many days.
    pub days: u32,
    /// Runs per state.
    pub run_counts: RunCounts,
    /// Answers per supplier, engine and method.
    pub answer_coverage: Vec<AnswerCoverage>,
    /// Ranks of keywords, at most 100.
    pub organic_ranks: Vec<RankLine>,
}

/// The newest items of a list of a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ListAsked {
    /// The project.
    pub project: ProjectId,
    /// How many, 1 to [`LARGEST_LIST`].
    pub limit: u32,
}

impl ListAsked {
    /// The limit when it is in range, else a permanent error for the log.
    pub fn checked_limit(self) -> Answer<usize> {
        if (1..=LARGEST_LIST).contains(&self.limit) {
            return Ok(usize::try_from(self.limit).unwrap_or(usize::MAX));
        }
        let log = format!("a list of {} items", self.limit);
        Err(CallError::permanent("out_of_range", log))
    }
}

/// Where an action stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ActionStatus {
    /// Nobody took it up.
    Open,
    /// Somebody works on it.
    InProgress,
    /// Done, not checked yet.
    Implemented,
    /// A later run no longer finds the problem.
    Verified,
    /// Not done, on purpose.
    Dismissed,
}

/// An action made from a recommendation, with its texts.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ActionItem {
    /// Its id.
    pub id: ActionId,
    /// The run of the recommendation.
    pub run: RunId,
    /// The position of the recommendation in the run.
    pub position: u32,
    /// What to do.
    pub title: String,
    /// Why.
    pub reason: String,
    /// How urgent.
    pub priority: Priority,
    /// Where it stands.
    pub status: ActionStatus,
    /// When it was made.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub created_at: OffsetDateTime,
}

/// A saved check of the watchlist.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Watch {
    /// Its id.
    pub id: WatchId,
    /// What a person calls it.
    pub name: String,
    /// What kind of check, such as `prompt` or `keyword`.
    pub kind: String,
    /// The supplier.
    pub provider: String,
    /// The operation.
    pub capability: String,
    /// When it was saved.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub created_at: OffsetDateTime,
}

/// A brief prepared from a completed run.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Brief {
    /// Its id.
    pub id: BriefId,
    /// The run.
    pub run: RunId,
    /// Its title.
    pub title: String,
    /// When it was prepared.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub created_at: OffsetDateTime,
}
