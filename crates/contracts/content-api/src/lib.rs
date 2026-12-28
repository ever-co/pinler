// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `content`, `content.plan@1`.
//!
//! Site data turns a row of its opportunities, a query almost on the first page or a page losing clicks, into a
//! headline of the content plan with a brief that says why. The module `content` puts each headline through the gate of
//! its plan, the same as a headline a person adds: a skipped one comes back with its place, its code and the reason a
//! person reads. With the feature `testing` there is a fake that reads the plans from a file and keeps what it was
//! asked.
//!
//! [`ArticlePublished`] and [`ArticleUnpublished`] tell what happened on the site of a project.

mod event;
#[cfg(feature = "testing")]
pub mod testing;

pub use event::{ArticlePublished, ArticleUnpublished};
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::problem::Problem;
pub use ever_pinler_projects_api::{ProjectId, project_not_found};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The most headlines one call adds.
pub const MOST_HEADLINES: usize = 100;
/// The longest headline, in characters.
pub const LONGEST_HEADLINE: usize = 160;
/// The longest brief, in characters.
pub const LONGEST_BRIEF: usize = 5_000;
/// The longest search query, in characters.
pub const LONGEST_QUERY: usize = 200;

/// A headline to add, with what the article should cover.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NewHeadline {
    /// The headline, 1 to [`LONGEST_HEADLINE`] characters.
    pub headline: String,
    /// What the article should cover and why, up to [`LONGEST_BRIEF`] characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<String>,
    /// The search query the article answers, up to [`LONGEST_QUERY`] characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
}

/// Headlines for the plan of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HeadlinesAsked {
    /// The project.
    pub project: ProjectId,
    /// 1 to [`MOST_HEADLINES`] headlines, in order.
    pub headlines: Vec<NewHeadline>,
}

impl HeadlinesAsked {
    /// Refuses no headline or more than [`MOST_HEADLINES`], for the log. Whoever implements [`ContentPlan`] asks this
    /// first; a headline that breaks a rule of the plan is skipped, not refused.
    pub fn check(&self) -> Answer<()> {
        if (1..=MOST_HEADLINES).contains(&self.headlines.len()) {
            return Ok(());
        }
        let log = format!(
            "{} headlines, and 1 to {MOST_HEADLINES} are taken",
            self.headlines.len()
        );
        Err(CallError::permanent("invalid_headlines", log))
    }
}

/// A headline the plan took.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AddedHeadline {
    /// Its place in the call, counted from 0.
    pub index: u32,
    /// The headline in the plan.
    pub id: Uuid,
    /// Its text.
    pub headline: String,
}

/// A headline the gate of the plan skipped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SkippedHeadline {
    /// Its place in the call, counted from 0.
    pub index: u32,
    /// Its text.
    pub text: String,
    /// The rule it broke, such as `duplicate-headline` or `headline-too-long`.
    pub code: String,
    /// What a person reads.
    pub reason: String,
}

/// What the plan did with the headlines.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct HeadlinesAdded {
    /// The headlines it took, in order.
    pub added: Vec<AddedHeadline>,
    /// The headlines it skipped, in order.
    pub skipped: Vec<SkippedHeadline>,
}

contract! {
    /// The content plan of the projects of the workspace a call is for.
    pub trait ContentPlan = "content.plan" @ 1, Service {
        /// Adds the headlines to the plan as added by a person, each through the gate of the plan, in the transaction
        /// of the caller. A repeat finds them planned and skips them as `duplicate-headline`. A project of another
        /// workspace is [`project_not_found`].
        fn add_headlines(in transaction, HeadlinesAsked) -> Result<HeadlinesAdded, Problem>
            as "add-headlines", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use serde_json::json;

    use super::*;

    fn asked(count: usize) -> HeadlinesAsked {
        let one = NewHeadline {
            headline: "How to pick running shoes".to_owned(),
            brief: None,
            query: Some("running shoes".to_owned()),
        };
        HeadlinesAsked {
            project: ProjectId(Uuid::nil()),
            headlines: vec![one; count],
        }
    }

    #[test]
    fn headlines_are_added_in_the_transaction_of_the_caller() {
        let operations = <dyn ContentPlan as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        assert_eq!(marks, [("add-headlines", Resend::Safe, true)]);
        let name = <dyn ContentPlan as Contract>::CONTRACT.to_string();
        assert_eq!(name, "content.plan@1");
    }

    #[test]
    fn a_call_holds_one_to_a_hundred_headlines() {
        assert_eq!(asked(1).check(), Ok(()));
        assert_eq!(asked(MOST_HEADLINES).check(), Ok(()));
        for wrong in [0, MOST_HEADLINES + 1] {
            let refused = asked(wrong).check().expect_err("refused");
            assert_eq!(refused.code, "invalid_headlines");
        }
        let written = serde_json::to_value(&asked(1).headlines[0]).unwrap_or_default();
        let expected = json!({ "headline": "How to pick running shoes", "query": "running shoes" });
        assert_eq!(written, expected, "a missing brief is left out");
    }
}
