// SPDX-License-Identifier: Apache-2.0
//! A signal: something that happened, with its source and its day.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_people_api::CompanyId;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::{Date, OffsetDateTime};

use crate::day;
use crate::kind::{InTwo, SignalKind};
use crate::watch::WatchId;

/// How many signals one answer holds at most.
pub const MAX_FOUND: u32 = 100;

/// How many companies one question names at most, and one watch.
pub const MAX_COMPANIES: usize = 500;

/// For how many days back one can ask what a company had. A signal nobody used is kept as long.
const LONGEST_BACK: u16 = 180;

ever_pinler_core::id_type!(
    /// A signal.
    SignalId
);

/// Where a signal stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SignalState {
    /// Nobody looked at it yet.
    New,
    /// Somebody did.
    Seen,
    /// Somebody made something of it.
    Used,
    /// Somebody threw it out. It is in no answer of this contract.
    Out,
}

/// Why somebody threw a signal out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum OutWhy {
    /// It is about another company of the same name.
    AnotherCompany,
    /// It is not true, or old.
    NotTrue,
    /// It is true and of no use here.
    NotForUs,
    /// Somebody is named in it.
    PersonInIt,
}

/// The lines of a page that went and came.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Change {
    /// What stood there before.
    pub went: Vec<String>,
    /// What stands there now.
    pub came: Vec<String>,
}

/// Something that was found. The texts come from outside: they are data, and whoever gives them to a model marks them so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FoundSignal {
    /// Its id.
    pub id: SignalId,
    /// The watch that found it.
    pub watch: WatchId,
    /// What it is.
    pub kind: SignalKind,
    /// The company it is about, when the project knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub company: Option<CompanyId>,
    /// What people read.
    pub sentence: InTwo,
    /// The day it happened, or the day it was seen when [`is_day_known`](Self::is_day_known) says no.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub happened_on: Date,
    /// Whether the source tells the day.
    pub is_day_known: bool,
    /// When it was found.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub found_at: OffsetDateTime,
    /// The address where it can be read. A finding without one is not kept.
    pub source_url: String,
    /// What people call the source.
    pub source_name: String,
    /// How many of its kind it stands for: "Lua has 6 new job ads" is one signal of 6.
    pub count: u32,
    /// The lines of a page that changed. Only of the kind [`SignalKind::PAGE`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<Change>,
    /// Where it stands.
    pub state: SignalState,
}

/// The question what was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskFound {
    /// The project.
    pub project: ProjectId,
    /// Only what was found at this moment or later.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub since: Option<OffsetDateTime>,
    /// Only these kinds. Every kind without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<SignalKind>,
    /// Only about this company.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub company: Option<CompanyId>,
    /// Only of this watch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watch: Option<WatchId>,
    /// Only these signals, at most [`MAX_FOUND`], for whoever heard of them by an event. All without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<SignalId>,
    /// How many, 1 to [`MAX_FOUND`].
    pub limit: u32,
}

impl AskFound {
    /// Refuses a number outside its limits. Whoever implements [`Watches`](crate::Watches) asks this first.
    pub fn check(&self) -> Answer<()> {
        let is_in = (1..=MAX_FOUND).contains(&self.limit);
        let most = usize::try_from(MAX_FOUND).unwrap_or(usize::MAX);
        if is_in && self.ids.len() <= most {
            return Ok(());
        }
        let (limit, ids) = (self.limit, self.ids.len());
        let log = format!("{limit} signals and {ids} ids, and 1 to {MAX_FOUND} are given");
        Err(CallError::permanent("out_of_range", log))
    }
}

/// The question which companies had a signal of a kind, for a rule of a segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskAtCompanies {
    /// The project.
    pub project: ProjectId,
    /// The companies, at most [`MAX_COMPANIES`].
    pub companies: Vec<CompanyId>,
    /// The kind.
    pub kind: SignalKind,
    /// In how many days, today with them: 1 to 180.
    pub days: u16,
}

impl AskAtCompanies {
    /// Refuses more than [`MAX_COMPANIES`] and days nobody kept. Whoever implements [`Watches`](crate::Watches) asks this
    /// first.
    pub fn check(&self) -> Answer<()> {
        let (count, days) = (self.companies.len(), self.days);
        if count <= MAX_COMPANIES && (1..=LONGEST_BACK).contains(&days) {
            return Ok(());
        }
        let log = format!(
            "{count} companies in {days} days, and at most {MAX_COMPANIES} in 1 to {LONGEST_BACK} are answered"
        );
        Err(CallError::permanent("out_of_range", log))
    }
}

/// Whether a company had one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Had {
    /// It had, and this is the last day.
    Yes(
        #[serde(with = "day")]
        #[schemars(with = "String", extend("format" = "date"))]
        Date,
    ),
    /// It is watched for this kind, and there was nothing.
    No,
    /// Nobody watches it for this kind, so nobody knows. That is no "no".
    NotWatched,
}

/// The answer for one company.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AtCompany {
    /// The company.
    pub company: CompanyId,
    /// What is known.
    pub had: Had,
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::date;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn a_question_has_its_limits() {
        let found = |limit: u32, ids: usize| AskFound {
            project: ProjectId(Uuid::nil()),
            since: None,
            kinds: Vec::new(),
            company: None,
            watch: None,
            ids: vec![SignalId(Uuid::nil()); ids],
            limit,
        };
        assert_eq!(found(1, 0).check(), Ok(()));
        assert_eq!(found(MAX_FOUND, 100).check(), Ok(()));
        for wrong in [found(0, 0), found(MAX_FOUND + 1, 0), found(1, 101)] {
            assert_eq!(wrong.check().expect_err("a mistake").code, "out_of_range");
        }
        let at = |companies: usize, days: u16| AskAtCompanies {
            project: ProjectId(Uuid::nil()),
            companies: vec![CompanyId(Uuid::nil()); companies],
            kind: SignalKind::JOB_ADS,
            days,
        };
        assert_eq!(at(MAX_COMPANIES, LONGEST_BACK).check(), Ok(()));
        for wrong in [at(MAX_COMPANIES + 1, 30), at(1, 0), at(1, 181)] {
            assert_eq!(wrong.check().expect_err("a mistake").code, "out_of_range");
        }
    }

    #[test]
    fn not_watched_is_no_no() {
        let written = |had| serde_json::to_value(had).expect("JSON");
        assert_eq!(
            written(Had::Yes(date!(2026 - 03 - 02))),
            json!({ "yes": "2026-03-02" })
        );
        assert_eq!(written(Had::No), json!("no"));
        assert_eq!(written(Had::NotWatched), json!("not-watched"));
        let back: Had = serde_json::from_value(json!({ "yes": "2026-03-02" })).expect("a day");
        assert_eq!(back, Had::Yes(date!(2026 - 03 - 02)));
    }
}
