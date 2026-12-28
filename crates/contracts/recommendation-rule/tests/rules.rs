// SPDX-License-Identifier: Apache-2.0
//! How recommendation rules run after a run: one after the other, with evidence that exists, without the workspace, and
//! never in the way of what the run found.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_plugin_api::client::LARGEST_RESULT;
use ever_pinler_recommendation_rule_api::testing::conformance::sample_project;
use ever_pinler_recommendation_rule_api::{
    Added, Evaluation, INVALID_EVIDENCE, RecommendationRules, with_recommendations,
};
use ever_pinler_research_provider_api::{Recommendation, RunResult};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::json;

/// Adds one recommendation with this evidence, named after how many the result had.
struct Counting {
    evidence: Vec<u64>,
    seen: Mutex<Vec<(Call, Evaluation)>>,
}

impl Counting {
    fn with(evidence: &[u64]) -> Arc<Self> {
        Arc::new(Self {
            evidence: evidence.to_vec(),
            seen: Mutex::default(),
        })
    }
}

#[async_trait]
impl RecommendationRules for Counting {
    async fn evaluate(&self, call: &Call, evaluation: Evaluation) -> Answer<Added> {
        let before = evaluation.result.recommendations.len();
        let mut seen = self.seen.lock().expect("what was seen");
        seen.push((call.clone(), evaluation));
        Ok(Added {
            recommendations: vec![Recommendation {
                priority: None,
                title: format!("After {before}"),
                reason: "It counts.".to_owned(),
                evidence: self.evidence.clone(),
            }],
        })
    }
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn found() -> RunResult {
    serde_json::from_value(json!({
        "observations": [
            { "kind": "rank", "label": "salons", "value": 3 },
            { "kind": "rank", "label": "hairdressers", "value": null },
        ],
        "recommendations": [{ "title": "Its own", "reason": "The provider said so.", "evidence": [0] }],
        "cost": { "amount": 0.01, "currency": "USD" },
    }))
    .expect("a result")
}

#[tokio::test]
async fn a_later_rule_sees_what_an_earlier_one_added() {
    let first = Counting::with(&[1]);
    let second = Counting::with(&[0, 1]);
    let rules: [Arc<dyn RecommendationRules>; 2] = [first, second.clone()];
    let judged = with_recommendations(&call(), &rules, &sample_project(), found()).await;
    assert_eq!(judged.left_out, []);
    let judged = judged.result;
    let titles: Vec<&str> = judged
        .recommendations
        .iter()
        .map(|one| one.title.as_str())
        .collect();
    assert_eq!(titles, ["Its own", "After 1", "After 2"]);
    assert_eq!(
        (&judged.observations, &judged.cost),
        (&found().observations, &found().cost)
    );
    let seen = second.seen.lock().expect("what was seen");
    let (asked, evaluation) = &seen[0];
    assert!(
        asked.workspace.is_none() && asked.connection.is_none(),
        "a rule sees neither the workspace nor an account"
    );
    assert_eq!(evaluation.project, sample_project());
}

/// Fails, as a rule in another program does when that program is gone.
struct Broken;

#[async_trait]
impl RecommendationRules for Broken {
    async fn evaluate(&self, _: &Call, _: Evaluation) -> Answer<Added> {
        Err(CallError::permanent("broken", "the rule stopped"))
    }
}

/// Adds two recommendations, the second with this many times this letter as its reason.
struct Repeating(char, u64);

#[async_trait]
impl RecommendationRules for Repeating {
    async fn evaluate(&self, _: &Call, _: Evaluation) -> Answer<Added> {
        let letters = usize::try_from(self.1).expect("a size in memory");
        let recommendation = |reason: String| Recommendation {
            priority: None,
            title: "Read all of it".to_owned(),
            reason,
            evidence: vec![0],
        };
        Ok(Added {
            recommendations: vec![
                recommendation("It is short.".to_owned()),
                recommendation(self.0.to_string().repeat(letters)),
            ],
        })
    }
}

/// What the run found was paid for. A rule that is wrong costs only its own additions.
#[tokio::test]
async fn a_rule_that_is_wrong_adds_nothing_and_the_others_go_on() {
    let wrong: [(Arc<dyn RecommendationRules>, &str, &str); 7] = [
        (Arc::new(Broken), "broken", "the rule stopped"),
        (Counting::with(&[]), "invalid_evidence", INVALID_EVIDENCE),
        (Counting::with(&[2]), "invalid_evidence", INVALID_EVIDENCE),
        (
            Counting::with(&[0, 2]),
            "invalid_evidence",
            INVALID_EVIDENCE,
        ),
        (
            Counting::with(&[u64::MAX]),
            "invalid_evidence",
            INVALID_EVIDENCE,
        ),
        (
            Arc::new(Repeating('\0', 1)),
            "invalid_text",
            "a recommendation holds",
        ),
        (
            Arc::new(Repeating('a', LARGEST_RESULT)),
            "too_large",
            "the result is longer than",
        ),
    ];
    for (rule, code, log) in wrong {
        let last = Counting::with(&[1]);
        let rules: [Arc<dyn RecommendationRules>; 3] = [Counting::with(&[0]), rule, last.clone()];
        let judged = with_recommendations(&call(), &rules, &sample_project(), found()).await;
        let titles: Vec<&str> = judged
            .result
            .recommendations
            .iter()
            .map(|one| one.title.as_str())
            .collect();
        assert_eq!(titles, ["Its own", "After 1", "After 2"], "{code}");
        assert_eq!(judged.result.observations, found().observations);
        assert_eq!(judged.result.cost, found().cost);
        let left_out = judged.left_out.iter();
        let left_out: Vec<(usize, &str)> =
            left_out.map(|one| (one.place, &*one.why.code)).collect();
        assert_eq!(left_out, [(1, code)]);
        let why = &judged.left_out[0].why;
        assert!(why.log.starts_with(log), "{}", why.log);
        let seen = last.seen.lock().expect("what was seen");
        assert_eq!(seen[0].1.result.recommendations.len(), 2, "{code}");
    }
}

#[tokio::test]
async fn without_a_rule_the_result_stays_as_it_is() {
    let judged = with_recommendations(&call(), &[], &sample_project(), found()).await;
    assert_eq!((judged.result, judged.left_out), (found(), Vec::new()));
}
