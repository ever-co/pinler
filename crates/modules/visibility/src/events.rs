// SPDX-License-Identifier: Apache-2.0
//! The events of the module. Each carries ids and states, and the amounts a person needs to act on it.

use ever_pinler_core::name::EventType;
use ever_pinler_events::{Audience, Event};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

/// An engine of a project stopped answering: a slot of it is past its time and grace without an answer since its last
/// one. Told once when it turns late; it is on time again with its next answer, or when it is switched off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EngineLate {
    pub(crate) project: Uuid,
    pub(crate) engine: Uuid,
    /// The plugin of the engine.
    #[schemars(extend("x-public" = "the id of a plugin is written in its manifest"))]
    pub(crate) plugin: String,
    /// The route of the engine.
    #[schemars(extend("x-public" = "the routes of an answer engine are written in the code of its plugin"))]
    pub(crate) route: String,
    /// The time of the first slot that went without an answer.
    #[serde(with = "ever_pinler_core::moment")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub(crate) since: OffsetDateTime,
}

impl Event for EngineLate {
    const TYPE: EventType = EventType::from_static("visibility.engine.late.v1");
    const DESCRIPTION: &'static str = "An answer engine of a project gave no answer past the time and grace of a slot since its last answer.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        Some(self.engine)
    }
}

/// The oldest answers of a project leave in two weeks, because they were kept for the months chosen. Until then the export
/// still holds them; their daily figures stay. Told once for each removal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AnswersLeaving {
    pub(crate) project: Uuid,
    /// The last day whose answers leave, as `YYYY-MM-DD`.
    #[schemars(extend("x-public" = "a day of the calendar"))]
    pub(crate) through: String,
    /// The day they leave, as `YYYY-MM-DD`.
    #[schemars(extend("x-public" = "a day of the calendar"))]
    pub(crate) leaves_on: String,
    /// How many answers leave.
    pub(crate) answers: u64,
}

impl Event for AnswersLeaving {
    const TYPE: EventType = EventType::from_static("visibility.answers.leaving.v1");
    const DESCRIPTION: &'static str = "The oldest answers of a project leave in two weeks, because they were kept for the months chosen; their daily figures stay.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        Some(self.project)
    }
}

/// The answers of the last seven days name the brand less than those of the seven days before, by more than chance
/// explains, over the prompts that were asked in both. Told once until three days went without it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VisibilityDropped {
    pub(crate) project: Uuid,
    /// The last of the seven days, as `YYYY-MM-DD`.
    #[schemars(extend("x-public" = "a day of the calendar"))]
    pub(crate) through: String,
    /// The share of answers that named the brand in the seven days before, from 0 to 1, over what was asked in both
    /// weeks: a prompt on an engine in a country.
    pub(crate) before: f64,
    /// The same in the last seven days.
    pub(crate) now: f64,
    /// The answers of the last seven days it is made of.
    pub(crate) answers: i64,
}

impl Event for VisibilityDropped {
    const TYPE: EventType = EventType::from_static("visibility.share.dropped.v1");
    const DESCRIPTION: &'static str = "The answers of the last seven days name the brand of a project less than those of the seven days before, by more than chance explains, over the prompts asked in both.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        Some(self.project)
    }
}

/// Prompts began to lead to competitors only: at least two of their answers cite a page of a competitor and none cites one
/// of the brand. Each prompt is told once until that is over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ContentGapsFound {
    pub(crate) project: Uuid,
    /// How many prompts began to.
    pub(crate) count: usize,
    /// Up to 20 of them.
    pub(crate) prompts: Vec<Uuid>,
}

impl Event for ContentGapsFound {
    const TYPE: EventType = EventType::from_static("visibility.gaps.found.v1");
    const DESCRIPTION: &'static str = "Prompts of a project began to lead to competitors only: their answers cite pages of competitors and none of the brand.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        Some(self.project)
    }
}

/// A comment on a prompt or an answer asks for this person: it names them, or they are to act on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommentAsks {
    pub(crate) project: Uuid,
    pub(crate) comment: Uuid,
    pub(crate) person: Uuid,
}

impl Event for CommentAsks {
    const TYPE: EventType = EventType::from_static("visibility.comment.asks.v1");
    const DESCRIPTION: &'static str = "A comment on a prompt or an answer of a project asks for a member of the workspace: it names them, or they are to act on it. Sent once for each person.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.comment)
    }
}

/// One figure of the brand in a week.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WeekFigure {
    pub(crate) value: f64,
    /// The same in the week before.
    pub(crate) before: Option<f64>,
    pub(crate) answers: i64,
    /// Too few answers to compare.
    pub(crate) few: bool,
    /// The difference is larger than chance explains.
    pub(crate) changed: bool,
}

/// An engine whose answers name the brand clearly more or less than the week before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WeekMove {
    pub(crate) engine: Uuid,
    #[schemars(extend("x-public" = "the name of a model is in every catalogue"))]
    pub(crate) route: String,
    pub(crate) value: f64,
    pub(crate) before: f64,
}

/// A week of a project came to its end and is counted: what the overview shows for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WeekSummed {
    pub(crate) project: Uuid,
    /// Its Monday and its Sunday, as `YYYY-MM-DD`.
    #[schemars(extend("x-public" = "a day of the calendar"))]
    pub(crate) from: String,
    #[schemars(extend("x-public" = "a day of the calendar"))]
    pub(crate) to: String,
    pub(crate) answers: i64,
    /// Shares from 0 to 1.
    pub(crate) visibility: Option<WeekFigure>,
    pub(crate) share_of_voice: Option<WeekFigure>,
    /// A place, from 1.
    pub(crate) position: Option<WeekFigure>,
    /// From 0 to 100.
    pub(crate) tone: Option<WeekFigure>,
    /// The largest clear moves of visibility by engine, at most three.
    pub(crate) moves: Vec<WeekMove>,
    /// The prompts that began to lead to competitors only.
    pub(crate) new_gaps: usize,
    /// The companies nobody tracks that no answer named before; none while the notes of the names are too young to tell.
    pub(crate) new_companies: Option<NewCompanies>,
}

/// Companies named for the first time since Pinler notes the names in the answers of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NewCompanies {
    pub(crate) count: usize,
    /// The day the notes begin, as `YYYY-MM-DD`.
    #[schemars(extend("x-public" = "a day of the calendar"))]
    pub(crate) since: String,
}

impl Event for WeekSummed {
    const TYPE: EventType = EventType::from_static("visibility.week.summed.v1");
    const DESCRIPTION: &'static str = "A week of a project is counted: the four figures of its overview, the clear moves by engine, new content gaps and companies named for the first time.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        Some(self.project)
    }
}

/// The monthly ceiling of the workspace stopped a sample of a project: its checks pause until the month ends or the
/// ceiling rises. Told once a month for each project it stops.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CeilingReached {
    pub(crate) project: Uuid,
    /// The month in UTC, as `YYYY-MM`.
    #[schemars(extend("x-public" = "a month of the calendar"))]
    pub(crate) month: String,
    /// The ceiling of the month and what it spent, in millionths of a US dollar.
    pub(crate) ceiling_micros: u64,
    pub(crate) spent_micros: u64,
}

impl Event for CeilingReached {
    const TYPE: EventType = EventType::from_static("visibility.ceiling.reached.v1");
    const DESCRIPTION: &'static str =
        "The monthly ceiling of the workspace stopped a sample of a project, so its checks pause.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        Some(self.project)
    }
}
