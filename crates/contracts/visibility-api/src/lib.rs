// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `visibility`, `visibility.figures@1`.
//!
//! Reports, alerts and the assistant read the four headline figures of a project. The module `mentions` reads the
//! pages engines cite beside competitors, to turn one into a prospect; `audits` reads the brand's cited pages and the
//! competitor pages cited for the same prompts, to score how quotable a page is; `mentions` and `content` read the
//! prompts. Every figure carries how many answers and pairs it rests on, so a caller never shows a number without its
//! base.

mod named;
#[cfg(feature = "testing")]
pub mod testing;

use ever_pinler_core::contract;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

pub use named::{
    AnswersNaming, MOST_NAMED_PROJECTS, MOST_NAMED_SPANS, NamedCompanies, NamedCompaniesAsked,
    NamedCompany, NamedInAnswers, NamedSpansAsked, ProjectNamed,
};

/// Below this many answers a figure is shown grey, without an arrow.
pub const FEW_ANSWERS: u64 = 30;

/// Below this many pairs a figure is shown grey, without an arrow.
pub const FEW_PAIRS: u64 = 3;

/// The longest period one question may cover, in days.
pub const LONGEST_PERIOD: u32 = 400;

/// What a person reads when a period ends before it starts or is too long.
pub const WRONG_PERIOD: &str = "Choose a period of 1 to 400 days that ends after it starts.";

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// Which answers a figure is made of.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct FigureFilter {
    /// The first day, in UTC.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub from: Date,
    /// The last day, in UTC.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub to: Date,
    /// Only these engines, by key. Empty for all.
    #[serde(default)]
    pub engines: Vec<String>,
    /// Only prompts with one of these tags. Empty for all.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Only these countries. Empty for all.
    #[serde(default)]
    pub countries: Vec<String>,
    /// Only branded prompts, only unbranded ones, or both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branded: Option<bool>,
}

impl FigureFilter {
    /// Every answer of these days.
    #[must_use]
    pub const fn days(from: Date, to: Date) -> Self {
        Self {
            from,
            to,
            engines: Vec::new(),
            tags: Vec::new(),
            countries: Vec::new(),
            branded: None,
        }
    }

    /// Refuses a period that ends before it starts or is longer than [`LONGEST_PERIOD`].
    pub fn check(&self) -> Result<(), Problem> {
        let days = (self.to - self.from).whole_days() + 1;
        if (1..=i64::from(LONGEST_PERIOD)).contains(&days) {
            return Ok(());
        }
        Err(Problem::bad_request(WRONG_PERIOD))
    }
}

/// The figures of a project for a filter.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct FiguresAsked {
    /// The project.
    pub project: ProjectId,
    /// Which answers.
    pub filter: FigureFilter,
}

/// One figure with the base it rests on.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Figure {
    /// The value: a share in percent, a place, or a score from 0 to 100. Nothing without answers.
    pub value: Option<f64>,
    /// The lower end of its interval at 95 percent.
    pub low: Option<f64>,
    /// The upper end.
    pub high: Option<f64>,
    /// How many answers it rests on.
    pub answers: u64,
    /// Over how many pairs of prompt, engine and country.
    pub pairs: u64,
}

impl Figure {
    /// A figure with no answer under it.
    pub const NONE: Self = Self {
        value: None,
        low: None,
        high: None,
        answers: 0,
        pairs: 0,
    };

    /// It rests on too few answers or pairs to be read as more than a hint.
    #[must_use]
    pub const fn is_few(&self) -> bool {
        self.answers < FEW_ANSWERS || self.pairs < FEW_PAIRS
    }

    /// What is wrong with it, for a figure that lies between `least` and `most`.
    #[must_use]
    pub fn problems(&self, least: f64, most: f64) -> Vec<String> {
        let mut problems = Vec::new();
        let inside = |one: Option<f64>| one.is_none_or(|one| (least..=most).contains(&one));
        if !inside(self.value) || !inside(self.low) || !inside(self.high) {
            problems.push(format!("a value outside {least} to {most}"));
        }
        if self.answers == 0 && self.value.is_some() {
            problems.push("a value without answers".to_owned());
        }
        if self.answers > 0 && self.pairs == 0 {
            problems.push("answers without a pair".to_owned());
        }
        if let (Some(value), Some(low), Some(high)) = (self.value, self.low, self.high)
            && !(low <= value && value <= high)
        {
            problems.push("a value outside its interval".to_owned());
        }
        problems
    }
}

/// The four headline figures of a project.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Figures {
    /// How often the brand is named, in percent of answers, every pair weighing the same.
    pub visibility: Figure,
    /// The brand's share of the mentions of tracked companies, in percent.
    pub share_of_voice: Figure,
    /// The brand's average place among tracked companies in the answers that name it.
    pub position: Figure,
    /// The tone of the answers that name it, from 0 (all negative) to 100 (all positive).
    pub tone: Figure,
    /// How many samples were planned in the period.
    pub planned: u64,
    /// How many of them have an answer. The rest are not checked and enter no figure.
    pub answered: u64,
}

/// Pages that engines cite beside competitors.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct CitingPagesAsked {
    /// The project.
    pub project: ProjectId,
    /// Only answers that name this competitor. Nothing for any competitor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub competitor: Option<Uuid>,
    /// Of the last this many days, 1 to [`LONGEST_PERIOD`].
    pub days: u32,
}

/// A page cited in an answer that names competitors and not the brand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CitingPage {
    /// The page, with tracking marks removed.
    pub url: String,
    /// Its host.
    pub domain: String,
    /// The prompt it answered.
    pub prompt_id: Uuid,
    /// The prompt's text.
    pub prompt: String,
    /// The answer.
    pub answer_id: Uuid,
    /// The passage of the answer that names the first competitor.
    pub passage: String,
    /// The competitors the answer names.
    pub competitors: Vec<Uuid>,
    /// When the answer came.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub cited_at: OffsetDateTime,
}

/// The pages engines cite for a project.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct CitedPagesAsked {
    /// The project.
    pub project: ProjectId,
    /// Of the last this many days, 1 to [`LONGEST_PERIOD`].
    pub days: u32,
}

/// Whose a cited page is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "owner", rename_all = "snake_case")]
pub enum PageOwner {
    /// The brand's own.
    Brand,
    /// A competitor's.
    Competitor {
        /// The competitor.
        company: Uuid,
    },
}

/// A page and the prompts it was cited for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CitedPage {
    /// The page, with tracking marks removed.
    pub url: String,
    /// Whose it is.
    pub owner: PageOwner,
    /// In how many answers it was cited.
    pub citations: u64,
    /// The prompts of those answers.
    pub prompts: Vec<Uuid>,
}

/// A prompt as other modules see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VisibilityPrompt {
    /// Its id.
    pub id: Uuid,
    /// The question.
    pub text: String,
    /// Its language.
    pub language: String,
    /// The country it is asked for, where it has its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// Its tags.
    pub tags: Vec<String>,
    /// It names the brand.
    pub branded: bool,
    /// It is asked.
    pub enabled: bool,
}

/// Refuses a count of days out of range.
pub fn check_days(days: u32) -> Result<(), Problem> {
    if (1..=LONGEST_PERIOD).contains(&days) {
        return Ok(());
    }
    Err(Problem::bad_request(WRONG_PERIOD))
}

/// The refusal for a project that does not exist or belongs to another workspace. Nobody learns which.
#[must_use]
pub fn project_not_found() -> Problem {
    Problem::not_found("Project was not found.")
}

contract! {
    /// The figures and sources of the projects of the workspace a call is for.
    pub trait Visibility = "visibility.figures" @ 1, Service {
        /// The four headline figures, each with its base.
        fn figures(FiguresAsked) -> Result<Figures, Problem> as "figures", resend Safe;
        /// Pages cited in answers that name competitors and not the brand, the newest first.
        fn citing_pages(CitingPagesAsked) -> Result<Vec<CitingPage>, Problem> as "citing-pages", resend Safe;
        /// The brand's cited pages and the competitor pages cited for the same prompts, the most cited first.
        fn cited_pages(CitedPagesAsked) -> Result<Vec<CitedPage>, Problem> as "cited-pages", resend Safe;
        /// The prompts of a project, the oldest first.
        fn prompts(ProjectId) -> Result<Vec<VisibilityPrompt>, Problem> as "prompts", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use serde_json::json;
    use time::macros::date;

    use super::*;

    #[test]
    fn every_question_only_reads() {
        let operations = <dyn Visibility as Contract>::operations();
        let marks: Vec<Resend> = operations.iter().map(|one| one.resend).collect();
        assert_eq!(marks, [Resend::Safe; 4]);
        let name = <dyn Visibility as Contract>::CONTRACT.to_string();
        assert_eq!(name, "visibility.figures@1");
    }

    #[test]
    fn a_period_runs_one_to_four_hundred_days() {
        let one = FigureFilter::days(date!(2026 - 12 - 01), date!(2026 - 12 - 01));
        assert_eq!(one.check(), Ok(()));
        let longest = FigureFilter::days(date!(2026 - 01 - 01), date!(2027 - 02 - 04));
        assert_eq!(longest.check(), Ok(()));
        let longer = FigureFilter::days(date!(2026 - 01 - 01), date!(2027 - 02 - 05));
        let backwards = FigureFilter::days(date!(2026 - 12 - 02), date!(2026 - 12 - 01));
        for wrong in [longer, backwards] {
            assert_eq!(wrong.check(), Err(Problem::bad_request(WRONG_PERIOD)));
        }
        let written = serde_json::to_value(&one).expect("JSON");
        assert_eq!(
            written,
            json!({
                "from": "2026-12-01", "to": "2026-12-01", "engines": [], "tags": [], "countries": []
            })
        );
        assert_eq!(check_days(400), Ok(()));
        assert_eq!(check_days(0), Err(Problem::bad_request(WRONG_PERIOD)));
    }

    #[test]
    fn a_figure_without_enough_answers_says_so() {
        let figure = Figure {
            value: Some(40.0),
            low: Some(30.0),
            high: Some(50.0),
            answers: 29,
            pairs: 5,
        };
        assert!(figure.is_few());
        assert!(
            !Figure {
                answers: 30,
                ..figure
            }
            .is_few()
        );
        assert!(
            Figure {
                answers: 300,
                pairs: 2,
                ..figure
            }
            .is_few()
        );
        assert_eq!(figure.problems(0.0, 100.0), Vec::<String>::new());
        let outside = Figure {
            value: Some(60.0),
            ..figure
        };
        assert_eq!(
            outside.problems(0.0, 100.0),
            ["a value outside its interval"]
        );
        let empty = Figure {
            answers: 0,
            ..figure
        };
        assert_eq!(empty.problems(0.0, 100.0), ["a value without answers"]);
        assert_eq!(Figure::NONE.problems(0.0, 100.0), Vec::<String>::new());
    }
}
