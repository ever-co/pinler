// SPDX-License-Identifier: Apache-2.0
//! A result with a count in every row does not make the rule write a recommendation for every row.

use ever_pinler_plugin_rule_broken_inbound_links::BrokenInboundLinks;
use ever_pinler_recommendation_rule_api::testing::conformance::sample_project;
use ever_pinler_recommendation_rule_api::{Evaluation, RecommendationRules as _};
use ever_pinler_research_provider_api::RunResult;
use ever_pinler_test_utils::{call_in, two_workspaces};
use peak_alloc::PeakAlloc;
use serde_json::json;

#[global_allocator]
static MEMORY: PeakAlloc = PeakAlloc;

#[tokio::test]
async fn it_takes_a_small_part_of_the_size_of_the_result() {
    let count = json!({ "kind": "link-metric", "label": "broken backlinks", "value": 2 });
    let result = json!({ "observations": vec![count; 30_000], "recommendations": [] }).to_string();
    let before = MEMORY.current_usage_as_mb();
    let result: RunResult = serde_json::from_str(&result).expect("a result");
    let evaluation = Evaluation {
        result,
        project: sample_project(),
    };
    let size = MEMORY.current_usage_as_mb() - before;
    assert!(size > 1.0, "{size} MB is no large result");
    let [workspace, _] = two_workspaces();
    MEMORY.reset_peak_usage();
    let before = MEMORY.current_usage_as_mb();
    let call = call_in(&workspace);
    let added = BrokenInboundLinks.evaluate(&call, evaluation);
    let added = added.await.expect("its recommendations");
    let peak = MEMORY.peak_usage_as_mb() - before;
    assert_eq!(added.recommendations.len(), 101);
    assert!(peak < size / 10.0, "{peak} MB for a result of {size} MB");
}
