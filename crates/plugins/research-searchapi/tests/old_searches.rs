// SPDX-License-Identifier: Apache-2.0
//! Every search the old code made in its tests, made again: the same requests, each once, and the same result.

use ever_pinler_plugin_research_searchapi::{ResearchSearchApi, STORED_ID};
use ever_pinler_supplier_evidence::testing::{
    OldEnd, answer_for_no_project, differences, golden_plans, old_calls, old_plans,
    plan_differences,
};

const PLANS: &str = include_str!("../../../../tests/golden/extensions/plan.json");
const ASSISTANTS: &str =
    include_str!("../../../../tests/golden/extensions/old-searchapi-consumers.json");
const RECORDINGS: [&str; 8] = [
    include_str!("../../../../tests/golden/extensions/old-api-local-grid.json"),
    include_str!("../../../../tests/golden/extensions/old-autocomplete.json"),
    include_str!("../../../../tests/golden/extensions/old-local-grid.json"),
    include_str!("../../../../tests/golden/extensions/old-rank-coverage.json"),
    include_str!("../../../../tests/golden/extensions/old-search-surface-evidence.json"),
    ASSISTANTS,
    include_str!("../../../../tests/golden/extensions/old-searchapi-resolve.json"),
    include_str!("../../../../tests/golden/extensions/old-searchapi.json"),
];

/// The clock stands still, so the pauses the supplier asks for take no time.
#[tokio::test(start_paused = true)]
async fn every_recorded_search_ends_as_it_did() {
    let calls = old_calls(&RECORDINGS, STORED_ID);
    let ended = |wanted: fn(&OldEnd) -> bool| calls.iter().filter(|call| wanted(&call.end)).count();
    assert_eq!(ended(|end| matches!(end, OldEnd::Result(_))), 55);
    assert_eq!(ended(|end| matches!(end, OldEnd::Failed(_))), 7);
    assert_eq!(ended(|end| matches!(end, OldEnd::Refused)), 7);
    assert_eq!(calls.len(), 55 + 7 + 7);
    assert_eq!(
        differences(&ResearchSearchApi, &calls).await,
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn every_recorded_plan_is_the_same() {
    let mut plans = old_plans(&RECORDINGS, STORED_ID);
    assert_eq!(plans.len(), 27);
    plans.extend(golden_plans(PLANS, STORED_ID));
    assert_eq!(plans.len(), 27 + 75);
    assert_eq!(
        plan_differences(&ResearchSearchApi, &plans).await,
        Vec::<String>::new()
    );
}

/// The visibility pages ask for no project, because they read the answer for every brand of a workspace themselves.
#[tokio::test]
async fn an_answer_for_no_project_has_its_text_and_its_links() {
    let calls = old_calls(&[ASSISTANTS], STORED_ID).into_iter();
    let turns = calls.filter(|call| call.name.contains("archives one consumer turn"));
    let mut assistants = Vec::new();
    for turn in turns {
        let read = answer_for_no_project(&ResearchSearchApi, STORED_ID, &turn).await;
        let answer = read.expect("an answer");
        assert_eq!(answer.text, "  A recorded statement.\n");
        let links: Vec<&str> = answer.links.iter().map(|link| link.url.as_str()).collect();
        assert_eq!(links, ["https://research.example/claim"]);
        assistants.push(turn.request.input["engine"].clone());
    }
    assert_eq!(assistants, ["chatgpt", "gemini"]);
}

#[tokio::test]
async fn a_rank_check_for_no_project_sends_nothing() {
    let calls = old_calls(&RECORDINGS, STORED_ID).into_iter();
    let mut checks = calls.filter(|call| call.request.operation == "rank");
    let mut check = checks.next().expect("a recorded rank check");
    check.request.project.domain.clear();
    let found = differences(&ResearchSearchApi, &[check]).await;
    let says = |part: &str| found.iter().any(|one| one.contains(part));
    assert!(says("the old code also sent"), "{found:?}");
    assert!(!says("the old code did not send"), "{found:?}");
    assert!(says("the domain of the project"), "{found:?}");
}
