// SPDX-License-Identifier: Apache-2.0
//! The numbers of `fixtures/acme-numbers.json`, which were worked out by hand from the made-up project.

use std::collections::BTreeMap;

use serde::Deserialize;
use time::{Date, OffsetDateTime};

use super::made_up::amount;
use crate::told::{Sums, WhyUnknown};
use crate::way::Way;

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// Results and money.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Count {
    results: u64,
    #[serde(default)]
    money: Vec<(i64, String)>,
    #[serde(default, rename = "remark")]
    _remark: String,
}

impl Count {
    pub(super) fn sums(&self) -> Sums {
        Sums {
            results: self.results,
            money: self.money.iter().map(amount).collect(),
        }
    }
}

/// A goal: two numbers and when the last result happened. Without them nobody counts it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OfGoal {
    pub(super) goal: u32,
    #[serde(default)]
    pub(super) so_far: Option<u64>,
    #[serde(default)]
    pub(super) last_week: Option<u64>,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub(super) last_at: Option<OffsetDateTime>,
    #[serde(default, rename = "remark")]
    _remark: String,
}

/// One row of the ways.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Row {
    pub(super) way: Way,
    results: u64,
    #[serde(default)]
    money: Vec<(i64, String)>,
    /// Nothing where nobody can know it.
    #[serde(default)]
    pub(super) after: Option<u64>,
    #[serde(default, rename = "remark")]
    _remark: String,
}

impl Row {
    pub(super) fn sums(&self) -> Sums {
        Sums {
            results: self.results,
            money: self.money.iter().map(amount).collect(),
        }
    }
}

/// The ways of a goal in some days.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OfWays {
    pub(super) goal: u32,
    #[serde(with = "day")]
    pub(super) first: Date,
    #[serde(with = "day")]
    pub(super) last: Date,
    pub(super) all: Count,
    pub(super) rows: Vec<Row>,
    pub(super) not_known: Count,
    pub(super) reasons: BTreeMap<WhyUnknown, u64>,
}

/// One mail.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OfMail {
    results: u64,
    #[serde(default)]
    money: Vec<(i64, String)>,
    pub(super) people: u64,
    pub(super) after: u64,
    pub(super) reached: u64,
    #[serde(with = "day")]
    pub(super) since: Date,
    #[serde(default)]
    pub(super) days: BTreeMap<String, u64>,
    #[serde(default, rename = "remark")]
    _remark: String,
}

impl OfMail {
    pub(super) fn sums(&self) -> Sums {
        Sums {
            results: self.results,
            money: self.money.iter().map(amount).collect(),
        }
    }
}

/// Some mails of one question.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OfRecords {
    pub(super) goal: u32,
    pub(super) mails: Vec<u32>,
    #[serde(default)]
    pub(super) people: Option<u32>,
    #[serde(default)]
    pub(super) tag: Option<String>,
    #[serde(default, with = "day::option")]
    pub(super) until: Option<Date>,
    pub(super) told: Vec<OfMail>,
    #[serde(default)]
    pub(super) by_tag: Option<Count>,
    #[serde(default)]
    pub(super) by_others: Option<Count>,
}

/// Two groups.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OfGroups {
    pub(super) goal: u32,
    pub(super) got: u32,
    pub(super) left_out: u32,
    pub(super) people: [u32; 2],
    pub(super) reached: [u32; 2],
}

/// All of them.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Numbers {
    #[serde(rename = "about")]
    _about: String,
    pub(super) goals: Vec<OfGoal>,
    pub(super) ways: Vec<OfWays>,
    pub(super) records: Vec<OfRecords>,
    pub(super) groups: Vec<OfGroups>,
}

impl Numbers {
    pub(super) fn acme() -> Self {
        let file = include_str!("../../fixtures/acme-numbers.json");
        serde_json::from_str(file).expect("the numbers")
    }
}
