// SPDX-License-Identifier: Apache-2.0
//! A goal: something that should happen, how it is counted, and how far it is.

use ever_pinler_projects_api::ProjectId;
use ever_pinler_site_data_api::figures::Money;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

use crate::measure::{Measure, NotMeasured};

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// How many goals a project has at most, those that are hidden not counted.
pub const MAX_GOALS: usize = 20;

/// The longest words of a goal, in characters.
pub const WHAT_LENGTH: usize = 60;

/// The most a goal can ask for.
pub const MOST_WANTED: u64 = 100_000_000;

/// How many days before a result count at most. Single clicks are kept no longer.
pub const LONGEST_WINDOW: u8 = 90;

ever_pinler_core::id_type!(
    /// A goal of a project.
    GoalId
);
ever_pinler_core::id_type!(
    /// One time that a goal was reached.
    ResultId
);

/// What makes a result.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum CountedBy {
    /// Somebody confirmed a sign-up.
    SignUp,
    /// Somebody filled in a form.
    Form,
    /// The server of the customer said so.
    Event,
    /// Somebody bought: their outcome became "won".
    Won,
    /// Another service counts for each day, such as key events of an analytics account. Such a goal knows no person and no
    /// single result.
    Days,
}

/// Which of the things a person followed gets the result.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Rule {
    /// The last one.
    #[default]
    Last,
    /// The first one.
    First,
    /// Each the same part.
    Equal,
    /// The later, the more: a step counts half for each seven days that it is older.
    Later,
}

/// Where a goal stands.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum GoalState {
    /// It counts.
    Open,
    /// Its last day is over. It keeps its number.
    Ended,
    /// It counts on, and the page leaves it out.
    Hidden,
}

/// Whether the counting works now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Health {
    /// Results come.
    Works,
    /// There was none yet, and nothing speaks against it.
    Waits,
    /// Results came often and then stopped.
    Quiet {
        /// The last day with one.
        #[serde(with = "day")]
        #[schemars(with = "String", extend("format" = "date"))]
        since: Date,
    },
    /// Nobody can count it now.
    NotMeasured(NotMeasured),
}

/// What one result is worth, as a person wrote it at the goal. It is never added to money that was really paid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Worth {
    /// The amount.
    pub money: Money,
    /// The day it was written.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub on: Date,
}

/// A goal and how far it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Goal {
    /// Its id.
    pub id: GoalId,
    /// Its project.
    pub project: ProjectId,
    /// What should happen, such as "teams on a trial".
    pub what: String,
    /// How many are wanted, 1 to [`MOST_WANTED`]. Without it the goal is a plain count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub how_many: Option<u64>,
    /// The last day, in the time zone of the project.
    #[serde(default, with = "day::option", skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub by: Option<Date>,
    /// The first day that counts. What was before that day was never counted, so nobody knows it.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub since: Date,
    /// What makes a result.
    pub counted_by: CountedBy,
    /// Which of the things a person followed gets it.
    pub rule: Rule,
    /// How many days before the result count for that, 1 to [`LONGEST_WINDOW`].
    pub window_days: u8,
    /// Whether it is the goal of the project. One is, or none.
    pub is_project_goal: bool,
    /// Where it stands.
    pub state: GoalState,
    /// How many results there are since the first day.
    pub so_far: Measure,
    /// How many of them are of the last seven days, today with them.
    pub last_week: Measure,
    /// When the last one happened.
    #[serde(
        default,
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub last_at: Option<OffsetDateTime>,
    /// Whether the counting works now.
    pub health: Health,
    /// What one is worth, when somebody wrote it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worth: Option<Worth>,
}

impl Goal {
    /// What contradicts itself in it, one sentence each.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let length = self.what.chars().count();
        if self.what.trim().is_empty() || length > WHAT_LENGTH {
            problems.push(format!("its words need 1 to {WHAT_LENGTH} characters"));
        }
        if self
            .how_many
            .is_some_and(|many| !(1..=MOST_WANTED).contains(&many))
        {
            problems.push(format!("it wants 1 to {MOST_WANTED}"));
        }
        if self.by.is_some_and(|by| by < self.since) {
            problems.push("it ends before it begins".to_owned());
        }
        if !(1..=LONGEST_WINDOW).contains(&self.window_days) {
            problems.push(format!("it looks back 1 to {LONGEST_WINDOW} days"));
        }
        let numbers = [&self.so_far, &self.last_week];
        problems.extend(numbers.into_iter().flat_map(Measure::problems));
        let is_counted = numbers.map(|number| number.value().is_some());
        if matches!(self.health, Health::NotMeasured(_)) && is_counted[1] {
            problems.push("nobody counts it, and it has a number of this week".to_owned());
        }
        if let [Some(so_far), Some(last_week)] = numbers.map(Measure::value)
            && last_week > so_far
        {
            problems.push("this week has more than all days together".to_owned());
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::{date, datetime};
    use uuid::Uuid;

    use super::*;
    use crate::measure::{Because, Figure};

    fn count(value: u64) -> Measure {
        Measure::counted("{value} so far", "Pinler", Figure::of_value(value))
    }

    fn trials() -> Goal {
        Goal {
            id: GoalId(Uuid::from_u128(1)),
            project: ProjectId(Uuid::from_u128(2)),
            what: "teams on a trial".to_owned(),
            how_many: Some(40),
            by: Some(date!(2027 - 01 - 31)),
            since: date!(2026 - 12 - 03),
            counted_by: CountedBy::Event,
            rule: Rule::Last,
            window_days: 30,
            is_project_goal: true,
            state: GoalState::Open,
            so_far: count(26),
            last_week: count(5),
            last_at: Some(datetime!(2026-12-20 10:14 UTC)),
            health: Health::Works,
            worth: None,
        }
    }

    #[test]
    fn a_goal_that_contradicts_itself_is_named() {
        assert_eq!(trials().problems(), [] as [&str; 0]);
        let silent = NotMeasured {
            because: Because::NotConnected,
            words: "no analytics account is connected".to_owned(),
        };
        let table = [
            Goal {
                what: String::new(),
                ..trials()
            },
            Goal {
                how_many: Some(0),
                ..trials()
            },
            Goal {
                by: Some(date!(2026 - 12 - 02)),
                ..trials()
            },
            Goal {
                window_days: 91,
                ..trials()
            },
            Goal {
                last_week: count(27),
                ..trials()
            },
            Goal {
                health: Health::NotMeasured(silent),
                ..trials()
            },
        ];
        for goal in table {
            assert_eq!(goal.problems().len(), 1, "{goal:?}");
        }
    }

    #[test]
    fn the_words_of_a_goal_for_programs_stay() {
        let quiet = Health::Quiet {
            since: date!(2026 - 12 - 15),
        };
        let written = json!([
            serde_json::to_value(CountedBy::SignUp).expect("JSON"),
            serde_json::to_value(Rule::default()).expect("JSON"),
            serde_json::to_value(GoalState::Open).expect("JSON"),
            serde_json::to_value(quiet).expect("JSON"),
            serde_json::to_value(Health::Waits).expect("JSON"),
        ]);
        let expected =
            json!(["sign-up", "last", "open", { "quiet": { "since": "2026-12-15" } }, "waits"]);
        assert_eq!(written, expected);
        let goal = serde_json::to_value(trials()).expect("JSON");
        let back: Goal = serde_json::from_value(goal).expect("a goal");
        assert_eq!(back, trials());
    }
}
