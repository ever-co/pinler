// SPDX-License-Identifier: Apache-2.0
//! The rule on the results it judges, by the kit of its contract.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::Arc;

use ever_pinler_plugin_rule_broken_inbound_links::BrokenInboundLinks;
use ever_pinler_recommendation_rule_api::testing::conformance;
use ever_pinler_recommendation_rule_api::{Evaluation, RecommendationRules};
use ever_pinler_research_provider_api::{Recommendation, RunResult};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::{Value, json};

struct Bench;

fn result(observations: &Value) -> RunResult {
    let result = json!({ "observations": observations, "recommendations": [] });
    serde_json::from_value(result).expect("a result")
}

fn investigate(count: &str, place: u64) -> Recommendation {
    let recommendation = json!({
        "priority": "medium",
        "title": "Investigate broken inbound links",
        "reason": format!("The supplier reported {count} broken backlinks. Inspect the individual referring and destination URLs before changing redirects."),
        "evidence": [place],
    });
    serde_json::from_value(recommendation).expect("a recommendation")
}

impl conformance::Bench for Bench {
    fn rule(&self) -> Arc<dyn RecommendationRules> {
        Arc::new(BrokenInboundLinks)
    }

    fn cases(&self) -> Vec<conformance::Case> {
        let count = |value: Value| json!({ "kind": "link-metric", "label": "broken backlinks", "value": value });
        let case = |name: &str, observations: Value, adds: Vec<Recommendation>| conformance::Case {
            name: name.to_owned(),
            result: result(&observations),
            adds,
        };
        vec![
            case(
                "a count behind another one",
                json!([{ "kind": "link-metric", "label": "backlinks", "value": 40 }, count(json!(3))]),
                vec![investigate("3", 1)],
            ),
            case(
                "two suppliers in one result, and a number with a point",
                json!([count(json!(12.0)), count(json!(2.5))]),
                vec![investigate("12", 0), investigate("2.5", 1)],
            ),
            case(
                "none, no number and another kind",
                json!([
                    count(json!(0)), count(Value::Null), count(json!("7")), count(json!(-1)),
                    { "kind": "rank", "label": "broken backlinks", "value": 5 },
                ]),
                Vec::new(),
            ),
        ]
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_recommendation_rule() {
    conformance::rule(&Bench).await;
}

/// A supplier could name every page with a broken link in a row of its own.
#[tokio::test]
async fn it_names_the_first_hundred_counts_and_how_many_others_there_are() {
    let count = json!({ "kind": "link-metric", "label": "broken backlinks", "value": 2 });
    let [workspace, _] = two_workspaces();
    for (rows, added) in [(100, 100), (101, 101), (250_000, 101)] {
        let evaluation = Evaluation {
            result: result(&Value::from(vec![count.clone(); rows])),
            project: conformance::sample_project(),
        };
        let call = call_in(&workspace);
        let said = BrokenInboundLinks.evaluate(&call, evaluation);
        let said = said.await.expect("its recommendations").recommendations;
        assert_eq!(said.len(), added, "{rows} rows");
        assert_eq!(said[99], investigate("2", 99));
        let Some(last) = said.get(100) else { continue };
        let others = rows - 100;
        let expected = format!(
            "The supplier reported broken backlinks in {others} more rows. Only the first 100 have a recommendation of their own."
        );
        assert_eq!((&last.reason, &last.evidence), (&expected, &vec![100]));
    }
}
