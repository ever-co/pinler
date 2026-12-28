// SPDX-License-Identifier: Apache-2.0
//! Every page the old code asked for in its tests, asked for again: the same request, once, and the same result.

use ever_pinler_plugin_research_prism::PrismGateway;
use ever_pinler_supplier_evidence::testing::{
    differences, golden_plans, old_calls, old_plans, plan_differences,
};

const PLANS: &str = include_str!("../../../../tests/golden/extensions/plan.json");
const RECORDINGS: [&str; 2] = [
    include_str!("../../../../tests/golden/extensions/missing-answers.json"),
    include_str!("../../../../tests/golden/extensions/old-prism.json"),
];

/// Every recorded page and every recorded plan of a gateway is the same.
async fn replays(gateway: PrismGateway, id: &str, pages: usize, plans: usize) {
    let calls = old_calls(&RECORDINGS, id);
    assert_eq!(calls.len(), pages);
    assert_eq!(differences(&gateway, &calls).await, Vec::<String>::new());
    let mut planned = old_plans(&RECORDINGS, id);
    planned.extend(golden_plans(PLANS, id));
    assert_eq!(planned.len(), plans);
    assert_eq!(
        plan_differences(&gateway, &planned).await,
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn places_answer_as_they_did() {
    replays(PrismGateway::Places, "prism-places", 2, 5 + 49).await;
}

#[tokio::test]
async fn forums_answer_as_they_did() {
    replays(PrismGateway::Forums, "prism-forums", 4, 5 + 25).await;
}
