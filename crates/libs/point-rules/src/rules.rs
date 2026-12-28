// SPDX-License-Identifier: Apache-2.0
//! The rules of a score.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The rules of one score. They come out of a file ([`Rules::read`]) and go back into one ([`Rules::to_yaml`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Rules {
    /// The name of the score in addresses and files.
    pub score: String,
    /// What it is about.
    pub about: About,
    /// The rules, in the order of the table.
    pub rules: Vec<Rule>,
}

/// What a score is about. The two are never added together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum About {
    /// People, only by what they did with us.
    People,
    /// Companies, by facts and signals.
    Companies,
}

/// One rule: one line of the table.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    /// What it asks for.
    pub when: When,
    /// The points for each time, from -100 to 100.
    pub points: i32,
    /// All its lines together give at most so many points. For points below 0 it is their size.
    pub at_most: Option<i32>,
}

/// What a rule asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum When {
    /// Something happened.
    Did {
        /// The id of the declaration.
        did: String,
        /// Each of these settings has one of the values.
        with: BTreeMap<String, Vec<String>>,
        /// None of these settings has one of the values.
        without: BTreeMap<String, Vec<String>>,
        /// Of several with the same value of this setting only the newest counts, and once.
        once_for: Option<String>,
        /// How fast it fades.
        half_in: HalfIn,
    },
    /// A fact about a company. It does not fade.
    Fact {
        /// The name of the fact.
        fact: String,
        /// What it has to say.
        test: Test,
    },
    /// People of the company who did something with us in the last days. Each of them gives the points.
    ActivePeople {
        /// So many days.
        days: u16,
    },
}

/// What a fact has to say.
#[derive(Debug, Clone, PartialEq)]
pub enum Test {
    /// A number between two. Both count, and one of them can be missing.
    Between(Option<f64>, Option<f64>),
    /// One of these words. With none, nobody has chosen yet, and the rule counts nothing.
    OneOf(Vec<String>),
}

/// The time in which points become half.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum HalfIn {
    /// A week.
    #[serde(rename = "7 days")]
    Days7,
    /// Two weeks.
    #[serde(rename = "14 days")]
    Days14,
    /// A month.
    #[serde(rename = "30 days")]
    Days30,
    /// Two months.
    #[serde(rename = "60 days")]
    Days60,
    /// Three months.
    #[serde(rename = "90 days")]
    Days90,
    /// Half a year.
    #[serde(rename = "6 months")]
    Months6,
    /// A year.
    #[serde(rename = "12 months")]
    Months12,
}

impl HalfIn {
    /// All of them, the fastest first.
    pub const ALL: [Self; 7] = [
        Self::Days7,
        Self::Days14,
        Self::Days30,
        Self::Days60,
        Self::Days90,
        Self::Months6,
        Self::Months12,
    ];

    /// The time in whole days.
    #[must_use]
    pub const fn days(self) -> u16 {
        match self {
            Self::Days7 => 7,
            Self::Days14 => 14,
            Self::Days30 => 30,
            Self::Days60 => 60,
            Self::Days90 => 90,
            Self::Months6 => 182,
            Self::Months12 => 365,
        }
    }

    /// The word of the file.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Days7 => "7 days",
            Self::Days14 => "14 days",
            Self::Days30 => "30 days",
            Self::Days60 => "60 days",
            Self::Days90 => "90 days",
            Self::Months6 => "6 months",
            Self::Months12 => "12 months",
        }
    }
}
