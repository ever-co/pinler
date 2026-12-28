// SPDX-License-Identifier: Apache-2.0
//! The index of answers: which sites it names for a topic and how often a site was named each month, as the old app
//! asked and read it.

use ever_pinler_core::contract::Answer;
use ever_pinler_plugin_research_dataforseo::DataForSeo;
use ever_pinler_research_provider_api::testing::conformance::sample_project;
use ever_pinler_research_provider_api::{Observation, RunResult};
use ever_pinler_supplier_evidence::testing::{
    OldCall, OldEnd, OldPlan, differences, golden_plans, old_calls, old_plans, plan_differences,
};
use serde_json::{Value, json};

use crate::operations::{PLANS, request, run};
use crate::support::{answering, call, host, provider};

const OLD: [&str; 3] = [
    include_str!("../../../../../tests/golden/extensions/fixture-market-index-transport.json"),
    include_str!("../../../../../tests/golden/extensions/old-api-market-index.json"),
    include_str!("../../../../../tests/golden/extensions/old-market-mentions.json"),
];
const INCONSISTENT: &str = "The supplier returned an inconsistent market index result.";

#[tokio::test]
async fn it_asks_and_answers_what_the_old_app_did() {
    let calls = old_calls(&OLD, "dataforseo");
    assert_eq!(calls.len(), 22);
    assert_eq!(differences(&DataForSeo, &calls).await, Vec::<String>::new());

    let is_answered = |old: &&OldCall| matches!(old.end, OldEnd::Result(_));
    let answered = calls.iter().filter(is_answered);
    for mut planted in answered.cloned() {
        if let OldEnd::Result(result) = &mut planted.end {
            result["observations"][0]["details"]["location"] = json!("Atlantis");
        }
        let found = differences(&DataForSeo, &[planted]).await;
        assert_eq!(found.len(), 1, "a planted difference: {found:?}");
    }
}

#[tokio::test]
async fn it_plans_as_the_old_app_did() {
    let mut plans = golden_plans(PLANS, "dataforseo");
    plans.retain(|plan| plan.request.operation.starts_with("market-"));
    assert_eq!(plans.len(), 102);
    plans.extend(old_plans(&OLD, "dataforseo"));
    assert_eq!(plans.len(), 114);
    let plans: Vec<OldPlan> = plans.into_iter().map(of_a_project).collect();
    assert_eq!(
        plan_differences(&DataForSeo, &plans).await,
        Vec::<String>::new()
    );
}

/// The old app could plan without a project, and stopped at the first of two wrong fields. The new one always has a
/// project and names both fields.
fn of_a_project(mut plan: OldPlan) -> OldPlan {
    plan.sentence
        .take_if(|said| said.starts_with("two at once"));
    let project = &plan.request.project;
    if project.domain.is_empty() && project.language.is_empty() {
        plan.request.project = sample_project();
    }
    plan
}

#[tokio::test]
async fn every_wrong_field_has_its_sentence() {
    let provider = provider(host(&answering(&json!({ "status": 200, "json": {} }))).build());
    let platform = "Indexed answer platform: choose one of google, chat_gpt.";
    let day = |label: &str| format!("{label} (YYYY-MM-DD): enter a date as YYYY-MM-DD.");
    let outside = "Choose a date between August 1, 2025 and today.";
    for (operation, input, sentence) in [
        (
            "market-sources",
            json!({ "keyword": "", "platform": "bing" }),
            format!("{platform} Buyer topic: enter a value."),
        ),
        (
            "market-history",
            json!({ "dateFrom": "2025-9-1", "dateTo": "yesterday" }),
            format!("{} {}", day("Start date"), day("End date")),
        ),
        (
            "market-history",
            json!({ "dateFrom": "2025-07-31", "dateTo": "2999-01-01" }),
            outside.to_owned(),
        ),
        (
            "market-history",
            json!({ "dateFrom": 20_250_901 }),
            "Start date (YYYY-MM-DD): enter a text.".to_owned(),
        ),
    ] {
        let planned = provider.plan(&call(), request(operation, &input)).await;
        let refused = planned.expect_err("a refusal");
        assert_eq!(refused.person, Some(sentence), "{operation} {input}");
    }
}

/// The findings of a kind for what the supplier says in the task of its answer.
async fn read(operation: &str, input: Value, said: Value) -> Answer<RunResult> {
    let mut task = json!({ "id": "task-1", "status_code": 20000 });
    let members = task.as_object_mut().expect("a task");
    members.extend(said.as_object().expect("the rest of the task").clone());
    let answer = json!({ "status_code": 20000, "tasks": [task] });
    let supplier = answering(&json!({ "status": 200, "json": answer }));
    run(&supplier, operation, &input).await
}

async fn sites(said: Value) -> Answer<RunResult> {
    read("market-sources", json!({ "keyword": " C++ 50% " }), said).await
}

async fn months(items: Value) -> Answer<RunResult> {
    let period = json!({ "dateFrom": "2025-09-30", "dateTo": "2025-12-01" });
    let count = items.as_array().map_or(0, Vec::len);
    let result = json!([{ "items": items, "items_count": count }]);
    read("market-history", period, json!({ "result": result })).await
}

fn named(site: &str) -> Value {
    json!({ "key": site, "mentions": 3 })
}

fn month(year: i64, month: i64) -> Value {
    json!({ "year": year, "month": month, "metrics": { "mentions": 1 } })
}

fn result_of(sites: &Value) -> Value {
    json!({ "result": [{ "aggregated_metrics": { "sources_domain": sites } }] })
}

fn labels(found: &RunResult) -> Vec<&str> {
    found
        .observations
        .iter()
        .map(|one| one.label.as_str())
        .collect()
}

#[tokio::test]
async fn the_months_come_in_their_order_and_those_nobody_asked_for_are_counted() {
    let sent = json!([
        month(2025, 12),
        month(2026, 1),
        month(2025, 9),
        month(2025, 10),
        month(2025, 8),
        month(2025, 8)
    ]);
    let found = months(sent).await.expect("the months");
    let receipt = "Supplier requests";
    assert_eq!(labels(&found), ["2025-09", "2025-10", "2025-12", receipt]);
    let details = found
        .observations
        .last()
        .and_then(|one| one.details.as_ref());
    let details = details.expect("the details of the receipt");
    assert_eq!(details["outsidePeriod"], 3);
    assert_eq!(details["returnedRows"], 3);
    assert_eq!(found.recommendations, []);
}

#[tokio::test]
async fn a_month_that_cannot_be_right_is_refused() {
    let without_mentions = json!({ "year": 2025, "month": 9, "metrics": {} });
    for (what, items) in [
        ("a month twice", json!([month(2025, 9), month(2025, 9)])),
        ("a month 13", json!([month(2025, 13)])),
        ("a year of two digits", json!([month(25, 9)])),
        ("no mentions", json!([without_mentions])),
        ("no month", json!(["2025-09"])),
    ] {
        let refused = months(items).await.expect_err(what);
        assert_eq!(refused.log, INCONSISTENT, "{what}");
    }
    let miscounted = json!({ "result": [{ "items": [month(2025, 9)], "items_count": 2 }] });
    let refused = read("market-history", json!({}), miscounted).await;
    assert_eq!(refused.expect_err("a wrong count").log, INCONSISTENT);
}

#[tokio::test]
async fn at_most_ten_sites_are_read_and_each_one_once() {
    let ten: Vec<Value> = (0..10)
        .map(|number| named(&format!("Site-{number}_a.Example")))
        .collect();
    let found = sites(result_of(&json!(ten))).await.expect("the sites");
    assert_eq!(found.observations.len(), 11);
    assert_eq!(labels(&found)[0], "site-0_a.example");
    assert_eq!(found.recommendations[0].evidence, [0, 1, 2]);

    let eleven = [ten.clone(), vec![named("one-more.example")]].concat();
    let negative = json!({ "key": "a.example", "mentions": -1 });
    let half = json!({ "key": "a.example", "mentions": 1, "ai_search_volume": 0.5 });
    for (what, said) in [
        ("eleven sites", result_of(&json!(eleven))),
        (
            "a site twice",
            result_of(&json!([named("a.example"), named("A.example")])),
        ),
        (
            "an address",
            result_of(&json!([named("https://a.example/")])),
        ),
        ("less than none", result_of(&json!([negative]))),
        ("half a search", result_of(&json!([half]))),
        ("no list", json!({ "result": [{}] })),
        ("no result", json!({ "result": [] })),
        (
            "rows where there are none",
            json!({ "status_code": 40102, "result": [{}] }),
        ),
        ("no id", json!({ "id": " ", "result": [] })),
    ] {
        let refused = sites(said).await.expect_err(what);
        assert_eq!(refused.log, INCONSISTENT, "{what}");
    }
}

#[tokio::test]
async fn an_answer_to_another_question_is_refused() {
    let result = result_of(&json!([named("a.example")]))["result"].clone();
    let about = |data: Value| json!({ "data": data, "result": result });
    let target = |keyword: &str, scope: &str| json!([{ "keyword": keyword, "search_scope": [scope], "search_filter": "include", "match_type": "word_match" }]);
    for data in [
        json!({ "platform": "google", "language_code": "en", "internal_list_limit": 5 }),
        json!({ "target": target("C%2B%2B 50%25", "question") }),
        json!({ "target": target("C++ 50%", "question") }),
    ] {
        let found = sites(about(data.clone())).await;
        let found: Vec<Observation> = found.expect("the sites").observations;
        assert_eq!(found.len(), 2, "{data}");
    }
    for data in [
        json!({ "platform": "chat_gpt" }),
        json!({ "language_code": null }),
        json!({ "location_name": "Atlantis" }),
        json!({ "target": [] }),
        json!({ "target": null }),
        json!({ "target": target("another topic", "question") }),
        json!({ "target": target("C++ 50%", "answer") }),
        json!({ "target": [{ "keyword": "C++ 50%" }] }),
    ] {
        let refused = sites(about(data.clone())).await;
        assert_eq!(
            refused.expect_err("another question").log,
            INCONSISTENT,
            "{data}"
        );
    }
}
