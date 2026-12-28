// SPDX-License-Identifier: Apache-2.0
//! One number of a part, or the reason why there is none. So no page shows a 0 that nobody counted.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::Date;

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// The longest words of a measure or a source, in characters.
const WORDS_LENGTH: usize = 120;

/// How many measures stand beside one way or record at most.
pub const MAX_MEASURES: usize = 3;

/// A number a part tells, or why it cannot.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Measure {
    /// What the number says, with the place `{value}`, and `{of}` where it is a part of something: `{value} clicked`,
    /// `named in {value} of {of} answers`.
    pub words: String,
    /// Who counted it, such as `Pinler` or the name of an analytics service.
    pub source: String,
    /// The number, or why there is none.
    pub told: MeasureTold,
}

/// Never both, and never neither.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum MeasureTold {
    /// It was counted.
    Counted(Figure),
    /// Nobody counted it.
    NotMeasured(NotMeasured),
}

/// A number and what it rests on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Figure {
    /// The number.
    pub value: u64,
    /// Of how many, where it is a part of something.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<u64>,
    /// Where the share lies when there are too few to name one number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub between: Option<PercentRange>,
    /// The same number for the same number of days directly before, where the part has them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Before>,
    /// The last day it counts, when that is not the last day that was asked about.
    #[serde(default, with = "day::option", skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<String>", extend("format" = "date"))]
    pub until: Option<Date>,
}

/// The number of the days before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Before {
    /// The number.
    pub value: u64,
    /// Of how many.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<u64>,
}

/// Two shares in percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct PercentRange {
    /// The lower one.
    pub low: u8,
    /// The higher one.
    pub high: u8,
}

/// Why there is no number.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct NotMeasured {
    /// The reason as a word for programs.
    pub because: Because,
    /// The reason for a person, as it goes on after "Not measured: ", such as `no analytics account is connected`.
    pub words: String,
}

/// The reasons.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Because {
    /// Something has to be connected first.
    NotConnected,
    /// The part is off here.
    SwitchedOff,
    /// The part did not answer in time, or could not.
    NoAnswer,
    /// It did not begin to count before these days ended.
    NotYet,
    /// Nobody can know it, such as who saw an answer of an engine.
    NobodyCanKnow,
}

impl Measure {
    /// A number.
    pub fn counted(words: impl Into<String>, source: impl Into<String>, figure: Figure) -> Self {
        Self {
            words: words.into(),
            source: source.into(),
            told: MeasureTold::Counted(figure),
        }
    }

    /// No number, with the reason.
    pub fn not_measured(
        words: impl Into<String>,
        source: impl Into<String>,
        because: Because,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            words: words.into(),
            source: source.into(),
            told: MeasureTold::NotMeasured(NotMeasured {
                because,
                words: reason.into(),
            }),
        }
    }

    /// The number, or nothing when there is none.
    #[must_use]
    pub const fn value(&self) -> Option<u64> {
        match &self.told {
            MeasureTold::Counted(figure) => Some(figure.value),
            MeasureTold::NotMeasured(_) => None,
        }
    }

    /// What is wrong with it, one sentence each. A measure with a problem is not shown.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for (what, text) in [("its words", &self.words), ("its source", &self.source)] {
            if text.trim().is_empty() || text.chars().count() > WORDS_LENGTH {
                problems.push(format!("{what} need 1 to {WORDS_LENGTH} characters"));
            }
        }
        if !self.words.contains("{value}") {
            problems.push("its words leave out {value}".to_owned());
        }
        match &self.told {
            MeasureTold::Counted(figure) => {
                let is_part = self.words.contains("{of}");
                problems.extend(figure.problems(is_part).into_iter().map(str::to_owned));
            }
            MeasureTold::NotMeasured(why) if why.words.trim().is_empty() => {
                problems.push("it does not say why there is no number".to_owned());
            }
            MeasureTold::NotMeasured(_) => {}
        }
        problems
    }
}

impl Figure {
    /// Only a number.
    #[must_use]
    pub fn of_value(value: u64) -> Self {
        Self {
            value,
            ..Self::default()
        }
    }

    /// A part of something.
    #[must_use]
    pub fn part(value: u64, of: u64) -> Self {
        Self {
            value,
            of: Some(of),
            ..Self::default()
        }
    }

    fn problems(&self, is_part: bool) -> Vec<&'static str> {
        let mut problems = Vec::new();
        if is_part != self.of.is_some() {
            problems.push("its words have {of} and the number is no part, or the other way round");
        }
        let is_whole = |value: u64, of: Option<u64>| of.is_none_or(|of| value <= of);
        let before = self.before;
        if !is_whole(self.value, self.of)
            || before.is_some_and(|before| !is_whole(before.value, before.of))
        {
            problems.push("it is more than what it is a part of");
        }
        if before.is_some_and(|before| before.of.is_some() != self.of.is_some()) {
            problems.push("the number before counts something else");
        }
        let is_range = |range: PercentRange| range.low <= range.high && range.high <= 100;
        if self
            .between
            .is_some_and(|range| self.of.is_none() || !is_range(range))
        {
            problems.push("its range is none");
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::date;

    use super::*;

    fn named(figure: Figure) -> Measure {
        Measure::counted("named in {value} of {of} answers", "Pinler", figure)
    }

    #[test]
    fn a_measure_is_a_number_or_a_reason() {
        let figure = Figure {
            before: Some(Before {
                value: 18,
                of: Some(118),
            }),
            until: Some(date!(2026 - 02 - 28)),
            ..Figure::part(31, 120)
        };
        let measure = named(figure);
        assert_eq!(measure.problems(), [] as [&str; 0]);
        assert_eq!(measure.value(), Some(31));
        let written = json!({
            "words": "named in {value} of {of} answers", "source": "Pinler",
            "told": { "counted": {
                "value": 31, "of": 120, "before": { "value": 18, "of": 118 }, "until": "2026-02-28",
            } },
        });
        assert_eq!(serde_json::to_value(&measure).expect("JSON"), written);
        let back: Measure = serde_json::from_value(written).expect("a measure");
        assert_eq!(back, measure);

        let reason = "no analytics account is connected";
        let none = Measure::not_measured("{value} visits", "Pinler", Because::NotConnected, reason);
        assert_eq!((none.value(), none.problems().len()), (None, 0));
        let told = json!({ "not-measured": { "because": "not-connected", "words": reason } });
        assert_eq!(serde_json::to_value(&none.told).expect("JSON"), told);
    }

    #[test]
    fn a_number_that_contradicts_itself_is_named() {
        let before = |value, of| Some(Before { value, of });
        let range = |low, high| Some(PercentRange { low, high });
        let table = [
            (Figure::of_value(3), "is no part"),
            (Figure::part(4, 3), "more than what it is a part of"),
            (
                Figure {
                    before: before(3, None),
                    ..Figure::part(1, 3)
                },
                "counts something else",
            ),
            (
                Figure {
                    before: before(4, Some(3)),
                    ..Figure::part(1, 3)
                },
                "more than what it is a part of",
            ),
            (
                Figure {
                    between: range(40, 20),
                    ..Figure::part(1, 3)
                },
                "its range is none",
            ),
        ];
        for (figure, expected) in table {
            let problems = named(figure).problems();
            assert!(
                problems.len() == 1 && problems[0].contains(expected),
                "{problems:?}"
            );
        }
        let silent = Measure::not_measured("clicks", " ", Because::NoAnswer, "");
        assert_eq!(silent.problems().len(), 3, "{:?}", silent.problems());
    }
}
