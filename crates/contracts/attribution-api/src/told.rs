// SPDX-License-Identifier: Apache-2.0
//! The table "How they came": each result in one row, once, and what is not known as a row of its own.

use std::collections::BTreeMap;

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_site_data_api::figures::Money;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::Date;

use crate::days::LONGEST_DAYS;
use crate::figures::ComeAfter;
use crate::goal::GoalId;
use crate::measure::Measure;
use crate::way::Way;

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// Results and the money they brought.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Sums {
    /// How many.
    pub results: u64,
    /// The money, each currency apart and in the order of their names. Nothing is converted. Empty when nobody named an
    /// amount, which is not the same as nothing paid.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub money: Vec<Money>,
}

/// The question how people came.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskWays {
    /// The project.
    pub project: ProjectId,
    /// The goal, or nothing for the goal of the project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<GoalId>,
    /// The first day, in the time zone of the project.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub first: Date,
    /// The last day.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub last: Date,
}

/// One way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WayRow {
    /// Its id.
    pub way: Way,
    /// What a person calls it.
    pub words: String,
    /// What there was, up to three numbers.
    #[serde(default)]
    pub was: Vec<Measure>,
    /// Visits from there, as the analytics account counts them.
    pub visits: Measure,
    /// The results given to it.
    pub came_from: Sums,
    /// People who did it later and got something of it.
    pub came_after: ComeAfter,
}

/// Why nobody knows how somebody came.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum WhyUnknown {
    /// It is being looked up. This takes less than a minute.
    Looking,
    /// The result says neither who it was nor from where they came.
    NobodySaid,
    /// It names a person nobody here knows, and not from where they came.
    PersonNotKnown,
    /// The person followed nothing in the days that count.
    FollowedNothing,
    /// The person asked not to be connected with what they do.
    NotToBeLinked,
    /// It happened before anybody noted what people follow.
    BeforeCounting,
    /// A part that could know it did not answer. It is asked again.
    PartSilent,
}

/// The results of one reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Reason {
    /// The reason.
    pub why: WhyUnknown,
    /// How many.
    pub results: u64,
}

/// The results nobody knows the way of.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NotKnown {
    /// All of them.
    pub sums: Sums,
    /// How many for each reason, the largest first. A reason without a result is left out.
    #[serde(default)]
    pub reasons: Vec<Reason>,
}

/// How people came in some days.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WaysTold {
    /// The goal.
    pub goal: GoalId,
    /// The first day that is counted. It is later than the one that was asked about when the goal began later.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub first: Date,
    /// The last one.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub last: Date,
    /// The ways.
    pub ways: Vec<WayRow>,
    /// What nobody knows. It is always told, also when it is the largest part.
    pub not_known: NotKnown,
    /// All results.
    pub all: Sums,
}

impl AskWays {
    /// Refuses days that end before they begin, and more than [`LONGEST_DAYS`].
    pub fn check(&self) -> Answer<()> {
        let count = (self.last - self.first).whole_days() + 1;
        if (1..=LONGEST_DAYS).contains(&count) {
            return Ok(());
        }
        let log = format!("{count} days, and 1 to {LONGEST_DAYS} are read at once");
        Err(CallError::permanent("wrong_days", log))
    }
}

impl Sums {
    /// Adds others to these, each currency to its own.
    pub fn add(&mut self, other: &Self) {
        self.results = self.results.saturating_add(other.results);
        for more in &other.money {
            let place = self
                .money
                .binary_search_by(|money| money.currency.cmp(&more.currency));
            match place {
                Ok(place) => {
                    let money = &mut self.money[place];
                    money.micros = money.micros.saturating_add(more.micros);
                }
                Err(place) => self.money.insert(place, more.clone()),
            }
        }
    }
}

impl WaysTold {
    /// What contradicts itself in it. Every result stands in one row, so the rows and what is not known add up to all.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let mut added = self.not_known.sums.clone();
        for row in &self.ways {
            added.add(&row.came_from);
            let numbers = row.was.iter().chain([&row.visits]);
            let wrong = numbers.flat_map(Measure::problems);
            problems.extend(wrong.map(|problem| format!("{}: {problem}", row.way)));
        }
        if added.results != self.all.results {
            let (rows, all) = (added.results, self.all.results);
            problems.push(format!("the rows have {rows} results and all are {all}"));
        }
        if amounts(&added) != amounts(&self.all) {
            problems.push("the money of the rows is not all the money".to_owned());
        }
        let reasons: u64 = self.not_known.reasons.iter().map(|one| one.results).sum();
        if reasons != self.not_known.sums.results {
            problems.push("a result that is not known has no reason".to_owned());
        }
        problems
    }
}

/// The amounts by currency. An amount of 0 is the same as none, because what was paid can be given back.
fn amounts(sums: &Sums) -> BTreeMap<&str, i64> {
    let money = sums.money.iter().filter(|money| money.micros != 0);
    money
        .map(|money| (money.currency.as_str(), money.micros))
        .collect()
}

#[cfg(test)]
mod tests {
    use time::macros::date;
    use uuid::Uuid;

    use super::*;
    use crate::measure::{Because, Figure};

    fn sums(results: u64, money: &[(&str, i64)]) -> Sums {
        let money = money.iter().map(|&(currency, amount)| Money {
            micros: amount * 1_000_000,
            currency: currency.to_owned(),
        });
        Sums {
            results,
            money: money.collect(),
        }
    }

    fn row(way: Way, came_from: Sums) -> WayRow {
        let reason = "no analytics account is connected";
        let visits =
            Measure::not_measured("{value} visits", "Pinler", Because::NotConnected, reason);
        WayRow {
            words: way.to_string(),
            way,
            was: vec![Measure::counted(
                "{value} live",
                "Pinler",
                Figure::of_value(3),
            )],
            visits,
            came_from,
            came_after: ComeAfter::NobodyCanKnow,
        }
    }

    fn told() -> WaysTold {
        WaysTold {
            goal: GoalId(Uuid::from_u128(1)),
            first: date!(2026 - 03 - 01),
            last: date!(2026 - 03 - 31),
            ways: vec![
                row(Way::E_MAILS, sums(7, &[("EUR", 1240)])),
                row(Way::SEARCH, sums(6, &[("EUR", 890), ("USD", 300)])),
            ],
            not_known: NotKnown {
                sums: sums(9, &[("EUR", 410)]),
                reasons: vec![
                    Reason {
                        why: WhyUnknown::FollowedNothing,
                        results: 8,
                    },
                    Reason {
                        why: WhyUnknown::NobodySaid,
                        results: 1,
                    },
                ],
            },
            all: sums(22, &[("EUR", 2540), ("USD", 300)]),
        }
    }

    #[test]
    fn the_rows_and_what_is_not_known_add_up_to_all() {
        assert_eq!(told().problems(), [] as [&str; 0]);
        let lost = WaysTold {
            all: sums(23, &[("EUR", 2540), ("USD", 300)]),
            ..told()
        };
        assert_eq!(lost.problems(), ["the rows have 22 results and all are 23"]);
        let mixed = WaysTold {
            all: sums(22, &[("EUR", 2840)]),
            ..told()
        };
        assert_eq!(
            mixed.problems(),
            ["the money of the rows is not all the money"]
        );
        let mut silent = told();
        silent.not_known.reasons.pop();
        assert_eq!(
            silent.problems(),
            ["a result that is not known has no reason"]
        );
    }

    #[test]
    fn sums_keep_each_currency_apart() {
        let mut added = Sums::default();
        for one in [
            sums(1, &[("USD", 300)]),
            sums(2, &[("CHF", 5), ("EUR", 49)]),
            sums(1, &[("EUR", -49)]),
        ] {
            added.add(&one);
        }
        assert_eq!(added, sums(4, &[("CHF", 5), ("EUR", 0), ("USD", 300)]));
        assert_eq!(
            amounts(&added),
            BTreeMap::from([("CHF", 5_000_000), ("USD", 300_000_000)])
        );
    }

    #[test]
    fn a_question_names_days_that_are_some() {
        let asked = |last| AskWays {
            project: ProjectId(Uuid::from_u128(1)),
            goal: None,
            first: date!(2026 - 03 - 01),
            last,
        };
        assert_eq!(asked(date!(2026 - 03 - 01)).check(), Ok(()));
        for wrong in [date!(2026 - 02 - 28), date!(2027 - 04 - 05)] {
            assert_eq!(
                asked(wrong).check().expect_err("refused").code,
                "wrong_days"
            );
        }
    }
}
