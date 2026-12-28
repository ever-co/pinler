// SPDX-License-Identifier: Apache-2.0
//! The numbers a watch reads, one a day for each thing.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::Date;

use crate::day;
use crate::watch::WatchId;

/// How many days one question covers at most: the 24 months the figures are kept.
pub const LONGEST_FIGURES: i64 = 732;

ever_pinler_core::id_type!(
    /// One thing of a watch: a company, a page, a repository.
    ThingId
);

/// The question about the figures of a watch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskFigures {
    /// The project.
    pub project: ProjectId,
    /// The watch.
    pub watch: WatchId,
    /// Only this thing of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thing: Option<ThingId>,
    /// Which number, by its name in the file of its kind, such as `stars`.
    pub measure: String,
    /// The first day.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub first: Date,
    /// The last day.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub last: Date,
}

impl AskFigures {
    /// Refuses days that end before they begin and more than [`LONGEST_FIGURES`]. Whoever implements
    /// [`Watches`](crate::Watches) asks this first.
    pub fn check(&self) -> Answer<()> {
        let count = (self.last - self.first).whole_days() + 1;
        if (1..=LONGEST_FIGURES).contains(&count) {
            return Ok(());
        }
        let log = format!("{count} days, and 1 to {LONGEST_FIGURES} are read at once");
        Err(CallError::permanent("wrong_days", log))
    }
}

/// The figure of a day.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DayFigure {
    /// The day.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub day: Date,
    /// The figure. Nothing when the day could not be read: a page draws a gap and never 0.
    pub value: Option<f64>,
}

/// The figures of one thing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ThingFigures {
    /// The thing.
    pub thing: ThingId,
    /// What people call it, such as a site or the name of a repository.
    pub name: String,
    /// Every day that was asked for, the oldest first.
    pub days: Vec<DayFigure>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::date;
    use uuid::Uuid;

    use super::*;

    fn ask(first: Date, last: Date) -> AskFigures {
        AskFigures {
            project: ProjectId(Uuid::nil()),
            watch: WatchId(Uuid::nil()),
            thing: None,
            measure: "stars".to_owned(),
            first,
            last,
        }
    }

    #[test]
    fn a_question_covers_up_to_two_years() {
        let last = date!(2026 - 03 - 02);
        let first = last - time::Duration::days(LONGEST_FIGURES - 1);
        assert_eq!(ask(first, last).check(), Ok(()));
        assert_eq!(ask(last, last).check(), Ok(()));
        let before = first.previous_day().expect("a day");
        for wrong in [ask(before, last), ask(last, first)] {
            assert_eq!(wrong.check().expect_err("a mistake").code, "wrong_days");
        }
    }

    #[test]
    fn a_day_that_was_not_read_is_written_as_nothing() {
        let day = date!(2026 - 03 - 02);
        let written = |value| serde_json::to_value(DayFigure { day, value }).expect("JSON");
        assert_eq!(written(None), json!({ "day": "2026-03-02", "value": null }));
        assert_eq!(
            written(Some(0.0)),
            json!({ "day": "2026-03-02", "value": 0.0 })
        );
    }
}
