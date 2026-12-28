// SPDX-License-Identifier: Apache-2.0
//! What every plugin of recommendation rules holds to.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_a_recommendation_rule() {
//!     conformance::rule(&LinksBench).await;
//! }
//! ```

use std::sync::Arc;

use ever_pinler_core::contract::Call;
use ever_pinler_plugin_api::testing::forms::both_forms;
use ever_pinler_research_provider_api::{Project, Recommendation, RunResult};
use ever_pinler_test_utils::{call_in, two_workspaces};

use crate::{RecommendationRules, with_recommendations};

/// One result a rule judges.
#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    /// What it shows, for the message of a failure.
    pub name: String,
    /// What the run found.
    pub result: RunResult,
    /// The recommendations the rule adds.
    pub adds: Vec<Recommendation>,
}

/// What the suite needs of the rule it tests.
pub trait Bench: Send + Sync {
    /// The rule under test.
    fn rule(&self) -> Arc<dyn RecommendationRules>;

    /// The results it judges.
    fn cases(&self) -> Vec<Case>;
}

/// The project every case is for.
#[must_use]
pub fn sample_project() -> Project {
    Project {
        domain: "salon.example.com".to_owned(),
        market: "GB".to_owned(),
        language: "en".to_owned(),
    }
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

/// Runs the whole suite against one rule, in both forms: it adds what each case names, the same each time, with
/// evidence the result has, and nothing to a result without findings. In a run a rule that breaks this is left out; here
/// it fails.
pub async fn rule(bench: &dyn Bench) {
    let mut cases = bench.cases();
    assert!(!cases.is_empty(), "the suite needs a result to judge");
    cases.push(Case {
        name: "a run that found nothing".to_owned(),
        result: RunResult::default(),
        adds: Vec::new(),
    });
    for (form, rule) in both_forms::<dyn RecommendationRules>(bench.rule()) {
        for case in &cases {
            let mut expected = case.result.clone();
            expected.recommendations.extend(case.adds.clone());
            for time in ["first", "second"] {
                let given = case.result.clone();
                let rules = [Arc::clone(&rule)];
                let judged = with_recommendations(&call(), &rules, &sample_project(), given).await;
                let left_out = &judged.left_out;
                assert!(left_out.is_empty(), "{form:?} {}: {left_out:?}", case.name);
                let result = judged.result;
                assert_eq!(result, expected, "{form:?} {}, the {time} time", case.name);
            }
        }
    }
}
