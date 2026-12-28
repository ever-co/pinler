// SPDX-License-Identifier: Apache-2.0
//! Buyer questions asked on answer routes: the watches and schedules that ask them, their pause, and their tracking.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_data_api::{EstimateId, ScheduleId, WatchId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use time::OffsetDateTime;

/// The operation of an answer route.
pub const ANSWERS: &str = "answers";

/// The most questions one call names.
pub const MAX_QUESTIONS: usize = 50;

/// The shortest interval of a schedule, in minutes.
pub const SHORTEST_INTERVAL: u32 = 15;

/// The longest interval of a schedule, in minutes: a year.
pub const LONGEST_INTERVAL: u32 = 525_600;

/// Fields of a request that follow the product profile and the saved competitors. A watch asked with older values of
/// them still asks the same question.
pub const QUESTION_CONTEXT: [&str; 2] = ["brand", "comparisonDomains"];

/// Some buyer questions of a project.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct QuestionsAsked {
    /// The project.
    pub project: ProjectId,
    /// The questions, at most [`MAX_QUESTIONS`].
    pub questions: Vec<String>,
}

impl QuestionsAsked {
    /// Refuses more than [`MAX_QUESTIONS`] questions, for the log.
    pub fn check(&self) -> Answer<()> {
        if self.questions.len() <= MAX_QUESTIONS {
            return Ok(());
        }
        let log = format!(
            "{} questions, and at most {MAX_QUESTIONS} are answered",
            self.questions.len()
        );
        Err(CallError::permanent("too_many", log))
    }
}

/// A watch of [`ANSWERS`] that asks a question, with its first schedule.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Route {
    /// The watch.
    pub watch: WatchId,
    /// Its supplier.
    pub provider: String,
    /// The engine it asks, as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// The model it asks, as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The first schedule that asks exactly what the watch asks, or nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schedule: Option<ScheduleId>,
    /// Its interval in minutes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval_minutes: Option<u32>,
    /// Whether it runs or is paused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// When it runs next.
    #[serde(
        default,
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub next_run_at: Option<OffsetDateTime>,
}

/// A question with the routes that ask it, the oldest watch first.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct QuestionRoutes {
    /// The question.
    pub question: String,
    /// Its routes.
    pub routes: Vec<Route>,
}

/// Every question asked on one answer route at one interval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TrackAsked {
    /// The project.
    pub project: ProjectId,
    /// The supplier of the route.
    pub provider: String,
    /// The values of the form of [`ANSWERS`] for each question, the question in `prompt`. At most [`MAX_QUESTIONS`].
    pub requests: Vec<Map<String, Value>>,
    /// The interval, [`SHORTEST_INTERVAL`] to [`LONGEST_INTERVAL`] minutes.
    pub interval_minutes: u32,
}

impl TrackAsked {
    /// Refuses too many requests, a request without its question or an interval out of range, for the log.
    pub fn check(&self) -> Answer<()> {
        let refused = |log: String| Err(CallError::permanent("invalid_tracking", log));
        if self.requests.len() > MAX_QUESTIONS {
            return refused(format!("{} questions to track", self.requests.len()));
        }
        if !(SHORTEST_INTERVAL..=LONGEST_INTERVAL).contains(&self.interval_minutes) {
            return refused(format!("an interval of {} minutes", self.interval_minutes));
        }
        let unasked = self
            .requests
            .iter()
            .position(|one| question_of(one).is_none());
        if let Some(index) = unasked {
            return refused(format!("request {index} has no question in `prompt`"));
        }
        Ok(())
    }
}

/// The question of a request: its `prompt`, when it is a text.
#[must_use]
pub fn question_of(request: &Map<String, Value>) -> Option<&str> {
    request.get("prompt").and_then(Value::as_str)
}

/// What tracking does with one question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TrackAction {
    /// A scheduled watch asks it exactly so already.
    Keep,
    /// A scheduled watch asks it with an older product name or competitors; it takes the new ones and keeps its timing.
    Update,
    /// A watch asks it without a schedule; it gets one.
    Schedule,
    /// Nothing asks it; a watch and a schedule are made.
    Create,
}

/// The step of one question.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct TrackStep {
    /// What happens.
    pub action: TrackAction,
    /// The question.
    pub question: String,
    /// The watch that asks it already.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watch: Option<WatchId>,
    /// The schedules of that watch.
    pub schedules: Vec<ScheduleId>,
}

/// What earlier runs of a series cost, when they all name one currency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HistoricalCost {
    /// The currency.
    pub currency: String,
    /// Of how many runs, up to the last 20.
    pub samples: u32,
    /// The least.
    pub minimum: f64,
    /// The most.
    pub maximum: f64,
    /// The mean.
    pub mean: f64,
}

/// A stored estimate of what a run costs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Estimate {
    /// Its id.
    pub id: EstimateId,
    /// The supplier.
    pub provider: String,
    /// The operation.
    pub capability: String,
    /// The series of the run.
    pub series: String,
    /// 1 when the run is metered, else 0.
    pub metered_runs: u8,
    /// The calls it plans, for a supplier counted per call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planned_calls: Option<u64>,
    /// What earlier runs of the series cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<HistoricalCost>,
    /// When it was made.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub created_at: OffsetDateTime,
}

/// The steps tracking would take, and the estimate of one run of the first question, stored with the others.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TrackPlan {
    /// One per request, in the order asked.
    pub steps: Vec<TrackStep>,
    /// The estimate.
    pub estimate: Estimate,
}

/// A question that a watch and a schedule ask now.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Tracked {
    /// The question.
    pub question: String,
    /// The watch.
    pub watch: WatchId,
    /// The schedule.
    pub schedule: ScheduleId,
}

/// What tracking did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct TrackOutcome {
    /// The questions that started to be tracked: made, or a watch that got its schedule.
    pub tracked: Vec<Tracked>,
    /// The questions whose watch and schedules took the new values.
    pub updated: Vec<Tracked>,
}
