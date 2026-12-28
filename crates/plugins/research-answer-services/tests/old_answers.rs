// SPDX-License-Identifier: Apache-2.0
//! Every question the old code asked in its tests, asked again: the same request, once, and the same result.

use ever_pinler_plugin_research_answer_services::AnswerService;
use ever_pinler_supplier_evidence::testing::{
    OldEnd, differences, golden_plans, old_calls, plan_differences,
};

const PLANS: &str = include_str!("../../../../tests/golden/extensions/plan.json");
const RECORDINGS: [&str; 5] = [
    include_str!("../../../../tests/golden/extensions/missing-answers.json"),
    include_str!("../../../../tests/golden/extensions/old-citation-evidence.json"),
    include_str!("../../../../tests/golden/extensions/old-numbered-citations.json"),
    include_str!("../../../../tests/golden/extensions/old-observed-model.json"),
    include_str!("../../../../tests/golden/extensions/old-suppliers.json"),
];

/// Every recorded question to a service ends as it did. So many of them had an answer, and so many had none.
async fn replays(service: AnswerService, id: &str, answered: usize, failed: usize) {
    let calls = old_calls(&RECORDINGS, id);
    let answers = calls
        .iter()
        .filter(|call| matches!(call.end, OldEnd::Result(_)));
    assert_eq!(answers.count(), answered);
    assert_eq!(calls.len(), answered + failed);
    assert_eq!(differences(&service, &calls).await, Vec::<String>::new());
    let plans = golden_plans(PLANS, id);
    assert_eq!(plans.len(), 1);
    assert_eq!(
        plan_differences(&service, &plans).await,
        Vec::<String>::new()
    );
}

/// The stream, its cost, a broken source, a stream that was cut, one that reported a failure and one that was too long.
#[tokio::test]
async fn brave_answers_as_it_did() {
    replays(AnswerService::Brave, "brave-answers", 9, 3).await;
}

#[tokio::test]
async fn exa_answers_as_it_did() {
    replays(AnswerService::Exa, "exa-answer", 2, 0).await;
}

/// One of them had no model saved, and nothing was sent.
#[tokio::test]
async fn grok_answers_as_it_did() {
    replays(AnswerService::Grok, "grok-search", 7, 1).await;
}

#[tokio::test]
async fn you_answers_as_it_did() {
    replays(AnswerService::You, "you-research", 4, 0).await;
}
