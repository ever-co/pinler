// SPDX-License-Identifier: Apache-2.0
//! Every search the old code made in its tests, made again: the same requests, each once, and the same result.

use ever_pinler_plugin_research_serpapi::{ResearchSerpApi, STORED_ID};
use ever_pinler_supplier_evidence::testing::{
    OldEnd, answer_for_no_project, differences, golden_plans, old_calls, old_plans,
    plan_differences,
};

const PLANS: &str = include_str!("../../../../tests/golden/extensions/plan.json");
const ANSWERS: &str = include_str!("../../../../tests/golden/extensions/old-suppliers.json");
const RECORDINGS: [&str; 11] = [
    include_str!("../../../../tests/golden/extensions/fixture-commercial-fetch.json"),
    include_str!("../../../../tests/golden/extensions/old-api-alerts.json"),
    include_str!("../../../../tests/golden/extensions/old-api-serpapi-answer-metering.json"),
    include_str!("../../../../tests/golden/extensions/old-autocomplete.json"),
    include_str!("../../../../tests/golden/extensions/old-news-search.json"),
    include_str!("../../../../tests/golden/extensions/old-rank-coverage.json"),
    include_str!("../../../../tests/golden/extensions/old-search-surface-evidence.json"),
    include_str!("../../../../tests/golden/extensions/old-serpapi-receipts.json"),
    ANSWERS,
    include_str!("../../../../tests/golden/extensions/old-video-search.json"),
    include_str!("../../../../tests/golden/extensions/old-video-transcript.json"),
];

/// The clock stands still, so the pauses before the archive is asked again take no time.
#[tokio::test(start_paused = true)]
async fn every_recorded_search_ends_as_it_did() {
    let calls = old_calls(&RECORDINGS, STORED_ID);
    let ended = |wanted: fn(&OldEnd) -> bool| calls.iter().filter(|call| wanted(&call.end)).count();
    assert_eq!(ended(|end| matches!(end, OldEnd::Result(_))), 48);
    assert_eq!(ended(|end| matches!(end, OldEnd::Failed(_))), 13);
    assert_eq!(ended(|end| matches!(end, OldEnd::Broken)), 5);
    assert_eq!(ended(|end| matches!(end, OldEnd::Refused)), 7);
    assert_eq!(
        differences(&ResearchSerpApi, &calls).await,
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn every_recorded_plan_is_the_same() {
    let mut plans = old_plans(&RECORDINGS, STORED_ID);
    assert_eq!(plans.len(), 42);
    plans.extend(golden_plans(PLANS, STORED_ID));
    assert_eq!(plans.len(), 42 + 34);
    assert_eq!(
        plan_differences(&ResearchSerpApi, &plans).await,
        Vec::<String>::new()
    );
}

/// The visibility pages ask for no project, because they read the answer for every brand of a workspace themselves.
#[tokio::test]
async fn an_answer_for_no_project_has_its_text_and_its_links() {
    let calls = old_calls(&[ANSWERS], STORED_ID).into_iter();
    let questions = calls.filter(|call| call.request.operation == "answers");
    let mut surfaces = Vec::new();
    for question in questions {
        let read = answer_for_no_project(&ResearchSerpApi, STORED_ID, &question).await;
        let answer = read.expect("an answer");
        assert_eq!(answer.text, "Example is a source.");
        let links: Vec<&str> = answer.links.iter().map(|link| link.url.as_str()).collect();
        assert_eq!(links, ["https://example.org/source"]);
        surfaces.push(question.request.input["engine"].clone());
    }
    assert_eq!(surfaces, ["google_ai_mode", "google_ai_overview"]);
}
