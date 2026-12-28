// SPDX-License-Identifier: Apache-2.0
//! The seam for research providers, `research.provider@1`.
//!
//! A provider offers kinds of research, each an [`Offer`] of its manifest with its own form and metering, under the
//! capability key that saved work names. Before a run starts, [`ResearchProvider::plan`] checks the whole input and
//! says how many supplier calls it will use, with no outside call. The run then answers observations,
//! recommendations and a cost.
//!
//! A buyer's question can be asked for no project: the domain of its [`Project`] is empty then, and the provider answers
//! without a word about pages of the project.
//!
//! A module reaches a provider through [`ProviderClient`], which keeps the rules around a call: an operation known by
//! its own name only, the four old sentences, the range of a planned count, the check of evidence and of size, and who
//! may tell a person why a run failed.
//!
//! [`Offer`]: ever_pinler_plugin_api::manifest::Offer

mod client;
pub mod old_shape;
mod result;
#[cfg(feature = "testing")]
pub mod testing;

use std::time::Duration;

use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError, Nothing};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};

pub use client::{
    INVALID_COUNT, KeywordSupplier, LARGEST_COUNT, NEEDS_CREDENTIALS, ProviderClient,
    UNKNOWN_OPERATION, UNSUPPORTED,
};
pub use result::{Cost, Observation, Observed, Priority, Recommendation, RunResult};

/// The longest a provider may take to answer one buyer's question, every request of that run together. Whoever waits for
/// an answer waits a little longer than this, or an answer that was paid for comes too late.
pub const LONGEST_ANSWER: Duration = Duration::from_mins(6);

/// What a plan and a run see of the project: nothing of the workspace and no secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Project {
    /// The project's domain, such as `example.com`.
    pub domain: String,
    /// The market, such as `GB`.
    pub market: String,
    /// The language, such as `en`.
    pub language: String,
}

/// What a person asked for: one kind of research of a provider, with the values of its form.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RunRequest {
    /// The capability key of the offer.
    pub operation: String,
    /// The values of its form, by field name.
    pub input: Map<String, Value>,
    /// The project it runs for.
    pub project: Project,
}

/// How many supplier calls a run will use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Plan {
    /// 1 when the run counts at all, else 0.
    pub metered_runs: u8,
    /// The calls it plans, for an offer counted per call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planned_calls: Option<u64>,
    /// What to reserve of the month: the planned calls, else the metered runs.
    pub units: u64,
}

impl Plan {
    /// The plan of an offer that costs nothing.
    pub const FREE: Self = Self {
        metered_runs: 0,
        planned_calls: None,
        units: 0,
    };

    /// The plan of an offer counted once per run.
    pub const PER_RUN: Self = Self {
        metered_runs: 1,
        planned_calls: None,
        units: 1,
    };

    /// The plan of an offer counted per call, with this many calls.
    #[must_use]
    pub const fn per_call(calls: u64) -> Self {
        Self {
            metered_runs: 1,
            planned_calls: Some(calls),
            units: calls,
        }
    }
}

/// A page the caller serves, in place of one the audit would read from the web.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ServedPage {
    /// Its address.
    pub url: String,
    /// The status it answers with.
    pub status: u16,
    /// Its content type.
    pub content_type: String,
    /// Its body.
    pub body: String,
}

/// A run over pages the caller serves, such as the made-up sites of a demonstration workspace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ServedRun {
    /// The run.
    pub run: RunRequest,
    /// The pages, by address. An address that is not among them is not found.
    pub pages: Vec<ServedPage>,
}

/// The most keywords one overview asks for.
pub const MOST_KEYWORDS: usize = 10;
/// The most characters of one of them.
pub const LONGEST_KEYWORD: usize = 80;

/// Figures for a few keywords, with the operator's own account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KeywordOverviewRequest {
    /// One to ten keywords of at most 80 characters.
    pub keywords: Vec<String>,
    /// The market.
    pub market: String,
    /// The language.
    pub language: String,
}

impl KeywordOverviewRequest {
    /// The request with every keyword trimmed. One without a keyword, with more than ten or with one that is blank or
    /// longer than 80 characters is refused, before anybody is called.
    pub fn checked(mut self) -> Answer<Self> {
        for keyword in &mut self.keywords {
            *keyword = keyword.trim().to_owned();
        }
        let is_counted = (1..=MOST_KEYWORDS).contains(&self.keywords.len());
        let is_sized = |keyword: &String| (1..=LONGEST_KEYWORD).contains(&keyword.chars().count());
        if is_counted && self.keywords.iter().all(is_sized) {
            return Ok(self);
        }
        let log = "one to ten keywords of 1 to 80 characters are asked for";
        Err(CallError::permanent("invalid_input", log))
    }
}

/// The figures of one keyword, each where the supplier has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct KeywordFigures {
    /// The keyword, as asked.
    pub keyword: String,
    /// How hard it is to rank for, from 0 to 100.
    pub difficulty: Option<Number>,
    /// How often it is searched in a month.
    pub search_volume: Option<Number>,
    /// How many advertisers bid on it, from 0 to 1.
    pub competition: Option<Number>,
    /// The same in a word.
    pub competition_level: Option<String>,
    /// What a click costs advertisers.
    pub cpc: Option<Number>,
}

/// The figures of every keyword, in the order asked, and what they cost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KeywordOverview {
    /// The figures.
    pub keywords: Vec<KeywordFigures>,
    /// What the supplier charged, in US dollars.
    pub cost: Option<Number>,
}

contract! {
    /// A research provider, connected by a workspace with its own account, or by the operator for every workspace.
    ///
    /// `plan` refuses an input with a permanent error and a sentence for a person that names the field. A run error is
    /// for the log only: retry later, permanent, or halt when the account cannot work until a person acts. Only a free
    /// offer of a provider that takes no account may add a sentence for a person, which a caller shows word for word. It
    /// names what failed and why. An offer or an operation a provider does not have is answered with a permanent error.
    pub trait ResearchProvider = "research.provider" @ 1, Connection {
        /// Checks the whole input and says how many supplier calls the run will use. It calls nobody and reads no secret.
        fn plan(RunRequest) -> Plan as "plan", resend Safe;
        /// Runs it. A repeat could be paid twice, so a lost answer is never asked again.
        fn run(RunRequest) -> RunResult as "run", resend Never;
        /// Whether the account is enough, for a provider whose manifest says that it answers this itself. Every other
        /// provider answers yes, and the host decides from the credentials alone. It calls nobody.
        fn configured(Nothing) -> bool as "configured", resend Safe;
        /// Runs it over pages the caller serves. Only the site audit has it.
        fn run_served(ServedRun) -> RunResult as "run-served", resend Never;
        /// Figures for a few keywords. Only a keyword supplier has it, and only the operator's account calls it. Asked for
        /// no keyword it calls nobody and refuses the input, so a caller can see that it is there.
        fn keyword_overview(KeywordOverviewRequest) -> KeywordOverview as "keyword-overview", resend Never;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;

    #[test]
    fn a_call_that_could_be_paid_twice_is_never_asked_again() {
        let operations = <dyn ResearchProvider as Contract>::operations();
        let marks: Vec<(&str, Resend)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend))
            .collect();
        let expected = [
            ("plan", Resend::Safe),
            ("run", Resend::Never),
            ("configured", Resend::Safe),
            ("run-served", Resend::Never),
            ("keyword-overview", Resend::Never),
        ];
        assert_eq!(marks, expected);
        let name = <dyn ResearchProvider as Contract>::CONTRACT.to_string();
        assert_eq!(name, "research.provider@1");
    }

    #[test]
    fn a_plan_says_the_units_to_reserve() {
        assert_eq!(Plan::FREE.units, 0);
        assert_eq!(Plan::PER_RUN.units, 1);
        let counted = Plan::per_call(9);
        let written = serde_json::to_value(counted).expect("JSON");
        let expected = serde_json::json!({ "metered_runs": 1, "planned_calls": 9, "units": 9 });
        assert_eq!(written, expected);
    }

    #[test]
    fn an_overview_is_for_one_to_ten_keywords_of_80_characters() {
        let asked = |keywords: Vec<String>| KeywordOverviewRequest {
            keywords,
            market: "GB".to_owned(),
            language: "en".to_owned(),
        };
        let long = |count: usize| "\u{e9}".repeat(count);
        let trimmed = asked(vec![format!(" {}\t", long(80)), "a".to_owned()]).checked();
        let expected = asked(vec![long(80), "a".to_owned()]);
        assert_eq!(trimmed, Ok(expected));
        assert!(asked(vec!["a".to_owned(); 10]).checked().is_ok());
        for wrong in [
            Vec::new(),
            vec!["a".to_owned(); 11],
            vec![long(81)],
            vec!["a".to_owned(), "  ".to_owned()],
        ] {
            let refused = asked(wrong).checked().expect_err("out of rule");
            assert_eq!(&*refused.code, "invalid_input");
        }
    }

    #[test]
    fn keyword_figures_keep_the_names_the_old_answer_had() {
        let figures: KeywordFigures = serde_json::from_value(serde_json::json!({
            "keyword": "salon booking",
            "difficulty": 31,
            "searchVolume": 880,
            "competition": 0.42,
            "competitionLevel": "MEDIUM",
            "cpc": null,
        }))
        .expect("figures");
        assert_eq!(figures.search_volume, Some(Number::from(880)));
        assert_eq!(figures.cpc, None);
    }
}
