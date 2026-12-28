// SPDX-License-Identifier: Apache-2.0
//! The kinds of research a workspace pays for: what the old app asked and answered about keywords, domains, links and
//! answers, what is refused before the supplier is called, and that a question is never sent twice.

use std::slice;
use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Failure};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_research_dataforseo::DataForSeo;
use ever_pinler_research_provider_api::testing::conformance::sample_project;
use ever_pinler_research_provider_api::{Plan, Project, RunRequest, RunResult};
use ever_pinler_supplier_evidence::testing::{
    OldCall, OldEnd, differences, golden_plans, old_calls, plan_differences,
};
use serde_json::{Value, json};

use crate::support::{answering, call, host, provider};

const OLD: [&str; 7] = [
    include_str!("../../../../../tests/golden/extensions/fixture-commercial-fetch.json"),
    include_str!("../../../../../tests/golden/extensions/missing-answers.json"),
    include_str!("../../../../../tests/golden/extensions/old-citation-evidence.json"),
    include_str!("../../../../../tests/golden/extensions/old-commercial-research.json"),
    include_str!("../../../../../tests/golden/extensions/old-observed-model.json"),
    include_str!("../../../../../tests/golden/extensions/old-rank-coverage.json"),
    include_str!("../../../../../tests/golden/extensions/old-suppliers.json"),
];
pub(crate) const PLANS: &str = include_str!("../../../../../tests/golden/extensions/plan.json");

/// Every kind with an input that is right.
pub(crate) fn right_inputs() -> [(&'static str, Value); 11] {
    let answers =
        json!({ "prompt": "Which salon is open?", "engine": "claude", "model": "a-model" });
    [
        ("market-sources", json!({ "keyword": "salons" })),
        ("market-history", json!({})),
        ("keywords", json!({ "keyword": "salons" })),
        ("rank", json!({ "keyword": "salons" })),
        ("backlinks", json!({})),
        ("links", json!({})),
        ("domain", json!({})),
        ("competitors", json!({})),
        ("keyword-gap", json!({ "competitor": "other.example" })),
        ("link-gap", json!({ "competitor": "other.example" })),
        ("answers", answers),
    ]
}

/// The kinds that are asked in one place and one language.
const IN_A_MARKET: &[&str] = &[
    "market-sources",
    "market-history",
    "keywords",
    "rank",
    "domain",
    "competitors",
    "keyword-gap",
];
/// The kinds about the site of the project, unless another site is filled in.
const OF_THE_PROJECT: &[&str] = &[
    "market-history",
    "rank",
    "backlinks",
    "links",
    "domain",
    "competitors",
    "keyword-gap",
    "link-gap",
];

/// What a run with a right input will cost. The old app counted the questions to the market index as calls.
pub(crate) fn planned(operation: &str) -> Plan {
    if is_of_the_index(operation) {
        Plan::per_call(1)
    } else {
        Plan::PER_RUN
    }
}

fn is_of_the_index(operation: &str) -> bool {
    operation.starts_with("market-")
}

pub(crate) fn request(operation: &str, input: &Value) -> RunRequest {
    RunRequest {
        operation: operation.to_owned(),
        input: input.as_object().expect("the values of a form").clone(),
        project: sample_project(),
    }
}

/// What the old app asked, with the marks of the recorder taken out.
fn old_runs() -> Vec<OldCall> {
    let calls = old_calls(&OLD, "dataforseo").into_iter();
    calls.map(without_marks).collect()
}

fn without_marks(mut old: OldCall) -> OldCall {
    let site = old.request.project.domain.trim_start_matches("www.");
    let site = json!([site]);
    match &mut old.end {
        OldEnd::Result(result) => {
            fill_in(result, &site);
            if old.request.operation == "domain" {
                by_name(result);
            }
        }
        // The words of the reader of JSON the old app had.
        OldEnd::Failed(sentence) if sentence.starts_with("Unexpected token") => {
            old.end = OldEnd::Refused;
        }
        _ => {}
    }
    old
}

/// The recorder wrote `<cycle>` for a list it had written before. The only one is the site that is left out.
fn fill_in(value: &mut Value, site: &Value) {
    if value.as_str() == Some("<cycle>") {
        *value = site.clone();
        return;
    }
    match value {
        Value::Array(items) => items.iter_mut().for_each(|item| fill_in(item, site)),
        Value::Object(members) => members.values_mut().for_each(|one| fill_in(one, site)),
        _ => {}
    }
}

/// The replay sends the members of an object in the order of their names, so the figures come back in that order. The
/// order of the supplier has a test of its own.
fn by_name(result: &mut Value) {
    let found = result["observations"].as_array_mut().expect("the findings");
    let name = |one: &Value| one["label"].as_str().unwrap_or_default().to_owned();
    if let Some((_, figures)) = found.split_last_mut() {
        figures.sort_by_key(name);
    }
}

/// The answer of the supplier with this result.
fn done(result: &Value) -> Value {
    let task = json!({ "id": "task-1", "status_code": 20000, "result": result });
    json!({ "status": 200, "json": { "status_code": 20000, "tasks": [task] } })
}

/// Runs one kind of research on what the supplier answers.
pub(crate) async fn run(
    supplier: &Arc<Recorded>,
    operation: &str,
    input: &Value,
) -> Answer<RunResult> {
    let provider = provider(host(supplier).build());
    provider.run(&call(), request(operation, input)).await
}

#[tokio::test]
async fn it_asks_and_answers_what_the_old_app_did() {
    let calls = old_runs();
    assert_eq!(calls.len(), 61);
    for (operation, _) in right_inputs() {
        let is_recorded = |old: &OldCall| old.request.operation == operation;
        let is_here = calls.iter().any(is_recorded);
        assert_ne!(is_here, is_of_the_index(operation), "{operation}");
    }
    assert_eq!(differences(&DataForSeo, &calls).await, Vec::<String>::new());
}

#[tokio::test]
async fn a_planted_difference_is_found() {
    let is_answered = |old: &OldCall| matches!(old.end, OldEnd::Result(_));
    let old = old_runs().into_iter().find(is_answered);
    let old = old.expect("a run with a result");
    let mut asked = old.clone();
    let another = json!("another keyword");
    asked.request.input.insert("keyword".to_owned(), another);
    let mut answered = old.clone();
    if let OldEnd::Result(result) = &mut answered.end {
        result["observations"][0]["value"] = json!(1_234_567);
    }
    assert_eq!(
        differences(&DataForSeo, slice::from_ref(&old)).await,
        Vec::<String>::new()
    );
    for planted in [asked, answered] {
        let found = differences(&DataForSeo, slice::from_ref(&planted)).await;
        assert_ne!(found, Vec::<String>::new());
    }
}

#[tokio::test]
async fn it_plans_as_the_old_app_did() {
    let mut plans = golden_plans(PLANS, "dataforseo");
    plans.retain(|plan| !is_of_the_index(&plan.request.operation));
    assert_eq!(plans.len(), 18);
    let found = plan_differences(&DataForSeo, &plans).await;
    assert_eq!(found, Vec::<String>::new());
}

#[tokio::test]
async fn a_right_input_is_one_paid_run() {
    let supplier = Arc::new(Recorded::default());
    let provider = provider(host(&supplier).build());
    let longest = [
        (
            "keywords",
            json!({ "keyword": "k".repeat(700), "locationCode": "2840" }),
        ),
        (
            "rank",
            json!({ "keyword": " salons ", "locationCode": 2840, "device": "mobile" }),
        ),
        ("links", json!({ "target": "WWW.Other.Example" })),
        ("backlinks", json!({ "target": null })),
        (
            "answers",
            json!({ "prompt": "p".repeat(4_000), "engine": "perplexity", "model": "m".repeat(150) }),
        ),
    ];
    for (operation, input) in right_inputs().into_iter().chain(longest) {
        let plan = provider.plan(&call(), request(operation, &input)).await;
        assert_eq!(plan, Ok(planned(operation)), "{operation} {input}");
    }
    assert_eq!(supplier.asked().len(), 0);
}

#[tokio::test]
async fn a_wrong_input_is_refused_before_anything_is_paid_for() {
    let place = "Provider location code (optional)";
    let target = "Target domain (defaults to this project)";
    let site = "enter a domain name such as example.com.";
    let long = |length: usize| "a".repeat(length);
    let wrong = [
        (
            "keywords",
            json!({ "keyword": long(701) }),
            "Seed keyword: use at most 700 characters.".to_owned(),
        ),
        (
            "keywords",
            json!({ "keyword": "salons", "locationCode": 0 }),
            format!("{place}: enter more than 0."),
        ),
        (
            "domain",
            json!({ "locationCode": "abc" }),
            format!("{place}: enter a number."),
        ),
        (
            "competitors",
            json!({ "locationCode": 28.5 }),
            format!("{place}: enter a whole number."),
        ),
        (
            "domain",
            json!({ "locationCode": 1e300 }),
            format!("{place}: enter 9007199254740991 or less."),
        ),
        (
            "rank",
            json!({ "keyword": "salons", "device": "watch" }),
            "Device: choose one of desktop, mobile.".to_owned(),
        ),
        (
            "backlinks",
            json!({ "target": "https://example.com/a" }),
            format!("{target}: {site}"),
        ),
        ("links", json!({ "target": 7 }), format!("{target}: {site}")),
        (
            "link-gap",
            json!({ "competitor": "two words" }),
            format!("Competing domain: {site}"),
        ),
        (
            "keyword-gap",
            json!({ "competitor": "www.SALON.example.com" }),
            "Choose a different competing domain.".to_owned(),
        ),
        (
            "answers",
            json!({ "prompt": long(4_001), "engine": "other", "model": long(151) }),
            "Buyer question: use at most 4000 characters. Model provider: choose one of chat_gpt, claude, gemini, \
             perplexity. Provider model identifier: use at most 150 characters."
                .to_owned(),
        ),
    ];
    let supplier = Arc::new(Recorded::default());
    let provider = provider(host(&supplier).build());
    for (operation, input, sentence) in wrong {
        let planned = provider.plan(&call(), request(operation, &input)).await;
        let planned = planned.expect_err("a refusal");
        assert_eq!(planned.person.as_ref(), Some(&sentence), "{operation}");
        let ran = provider.run(&call(), request(operation, &input)).await;
        let ran = ran.expect_err("a refusal");
        assert_eq!((&ran.log, &ran.person), (&sentence, &None), "{operation}");
    }
    assert_eq!(supplier.asked().len(), 0);
}

#[tokio::test]
async fn a_project_without_a_place_a_language_or_a_site_is_refused_before_anything_is_paid_for() {
    let supplier = Arc::new(Recorded::default());
    let provider = provider(host(&supplier).build());
    let project = |domain: &str, market: &str, language: &str| Project {
        domain: domain.to_owned(),
        market: market.to_owned(),
        language: language.to_owned(),
    };
    let site = "The domain of this project must be a domain name such as example.com.";
    let place = "A market or supplier location code is required.";
    let language = "A language is required.";
    let compared = [OF_THE_PROJECT, &["answers"]].concat();
    let cases = [
        (project("example.com", " ", "en"), place, IN_A_MARKET),
        (project("example.com", "GB", " "), language, IN_A_MARKET),
        (project("not a domain", "GB", "en"), site, &compared),
        (project("", "GB", "en"), site, OF_THE_PROJECT),
    ];
    for (project, sentence, refusing) in cases {
        for (operation, input) in right_inputs() {
            let asked = RunRequest {
                project: project.clone(),
                ..request(operation, &input)
            };
            let planned = provider.plan(&call(), asked.clone()).await;
            if !refusing.contains(&operation) {
                assert_eq!(planned, Ok(self::planned(operation)), "{operation}");
                continue;
            }
            let refused = planned.expect_err(operation);
            let said = refused.person.unwrap_or_default();
            assert!(said.contains(sentence), "{operation}: {said}");
            let refused = provider.run(&call(), asked).await;
            let refused = refused.expect_err(operation);
            assert!(refused.log.contains(sentence), "{operation}");
        }
    }
    assert_eq!(supplier.asked().len(), 0, "nothing was paid for");
    let with_code = RunRequest {
        project: project("example.com", "", "en"),
        ..request("domain", &json!({ "locationCode": 2840 }))
    };
    let planned = provider.plan(&call(), with_code).await;
    assert_eq!(planned, Ok(Plan::PER_RUN));
}

#[tokio::test]
async fn what_needs_no_site_of_the_project_runs_without_one() {
    let target = json!({ "target": "other.example" });
    let inputs = [
        ("market-sources", json!({ "keyword": "salons" })),
        ("market-history", target.clone()),
        ("keywords", json!({ "keyword": "salons" })),
        ("backlinks", target.clone()),
        ("links", target.clone()),
        ("domain", target.clone()),
        ("competitors", target),
    ];
    for (operation, input) in inputs {
        let supplier = answering(&json!({ "status": 503, "json": {} }));
        let provider = provider(host(&supplier).build());
        let mut asked = request(operation, &input);
        asked.project.domain = String::new();
        let planned = provider.plan(&call(), asked.clone()).await;
        assert_eq!(planned, Ok(self::planned(operation)), "{operation}");
        let busy = provider.run(&call(), asked).await;
        busy.expect_err("the supplier is busy");
        assert_eq!(supplier.asked().len(), 1, "{operation} is asked");
    }
}

#[tokio::test]
async fn a_model_and_the_index_have_as_long_as_the_supplier_gives_them() {
    for (operation, input) in right_inputs() {
        let supplier = answering(&json!({ "status": 503, "json": {} }));
        let busy = run(&supplier, operation, &input).await;
        busy.expect_err("the supplier is busy");
        let waits = supplier.asked()[0].options.timeout_ms;
        let expected = if operation == "answers" || is_of_the_index(operation) {
            125_000
        } else {
            90_000
        };
        assert_eq!(waits, expected, "{operation}");
    }
}

#[tokio::test]
async fn a_question_whose_answer_is_lost_is_not_asked_again() {
    for (operation, input) in right_inputs() {
        for reason in ["connection_closed", "timed_out"] {
            let supplier = answering(&json!({ "reason": reason }));
            let lost = run(&supplier, operation, &input).await;
            let lost = lost.expect_err("no answer");
            let end = (lost.code.as_ref(), lost.kind);
            let unknown = ("outcome_unknown", Failure::Permanent);
            assert_eq!(end, unknown, "{operation} {reason}");
            assert_eq!(supplier.asked().len(), 1, "{operation} {reason}");
        }
    }
}

/// A run that was paid for, or may have been, is never worth another try. One the supplier turned away is.
#[tokio::test]
async fn only_a_task_that_costs_nothing_may_be_tried_again() {
    let http = |status: u16| json!({ "status": status, "json": {} });
    let task = |code: u64| {
        let task = json!({ "id": "task-1", "status_code": code });
        json!({ "status": 200, "json": { "status_code": 20000, "tasks": [task] } })
    };
    let turned_away = ("supplier_busy", Failure::Retry);
    let unknown = ("outcome_unknown", Failure::Permanent);
    let account = ("account_refused", Failure::Halt);
    let ends = [
        (http(429), turned_away),
        (http(503), turned_away),
        (task(40202), turned_away),
        (task(40209), turned_away),
        (task(40101), turned_away),
        (http(500), unknown),
        (http(502), unknown),
        (http(504), unknown),
        (task(40103), unknown),
        (task(50000), unknown),
        (task(50401), unknown),
        (http(402), account),
        (task(40210), account),
    ];
    for (operation, input) in right_inputs() {
        for (answer, end) in &ends {
            let supplier = answering(answer);
            let failed = run(&supplier, operation, &input).await;
            let failed = failed.expect_err("no result");
            let ended = (failed.code.as_ref(), failed.kind);
            assert_eq!(ended, *end, "{operation} {answer}");
            assert_eq!(supplier.asked().len(), 1, "{operation} {answer}");
        }
    }
}

#[tokio::test]
async fn the_figures_of_a_domain_come_in_the_order_the_supplier_wrote_them() {
    let answer = r#"{"status_code":20000,"tasks":[{"id":"task-1","status_code":20000,"result":[{"items":[
        {"metrics":{"organic":{"pos_1":2,"etv":7.5,"count":13,"new_figure":4,"note":"text","is_up":null}}}
    ]}]}]}"#;
    let supplier = answering(&json!({ "status": 200, "text": answer }));
    let found = run(&supplier, "domain", &json!({})).await;
    let found = found.expect("the figures").observations;
    let found = found.iter().map(|one| {
        let unit = one.details.as_ref().and_then(|details| details.get("unit"));
        (one.label.as_str(), json!(one.value), unit.cloned())
    });
    let keywords = Some(json!("keywords"));
    let visits = Some(json!("estimated-visits-per-month"));
    let expected = [
        ("pos_1", json!(2), keywords.clone()),
        ("etv", json!(7.5), visits),
        ("count", json!(13), keywords.clone()),
        ("new_figure", json!(4), Some(Value::Null)),
        ("is_up", Value::Null, keywords),
        ("Supplier requests", json!(1), None),
    ];
    assert_eq!(found.collect::<Vec<_>>(), expected);
}

#[tokio::test]
async fn an_answer_to_another_question_is_refused() {
    let rows = json!([{ "domain": "a.example", "intersections": 1 }]);
    let whole = done(&json!([{
        "items_count": 1,
        "items": rows,
        "target": "salon.example.com",
        "language_code": "en",
    }]));
    let answered = run(&answering(&whole), "competitors", &json!({})).await;
    assert_eq!(answered.expect("the competitors").observations.len(), 2);
    for (what, result) in [
        (
            "another site",
            json!([{ "items": rows, "target": "b.example" }]),
        ),
        (
            "another language",
            json!([{ "items": rows, "language_code": "fr" }]),
        ),
        (
            "more rows than there are",
            json!([{ "items": rows, "items_count": 2 }]),
        ),
        ("no count", json!([{ "items": rows, "items_count": -1 }])),
        ("no list", json!([{ "items": { "0": {} } }])),
        (
            "no list although some were counted",
            json!([{ "items": null, "items_count": 1 }]),
        ),
        ("a row that is none", json!([{ "items": ["a.example"] }])),
        (
            "a row without a name",
            json!([{ "items": [{ "intersections": 1 }] }]),
        ),
        ("two results", json!([{ "items": rows }, { "items": rows }])),
        ("no result", json!([])),
    ] {
        let refused = run(&answering(&done(&result)), "competitors", &json!({})).await;
        let refused = refused.expect_err(what);
        assert_eq!(
            refused.log,
            "The supplier returned an incomplete or inconsistent commercial research result.",
            "{what}"
        );
    }
}

#[tokio::test]
async fn a_search_without_rows_is_an_answer_that_costs_something() {
    let task = json!({ "id": "task-1", "status_code": 40102, "result": null, "cost": 0.02 });
    let answer = json!({ "status": 200, "json": { "status_code": 20000, "tasks": [task] } });
    for (operation, input) in right_inputs() {
        let ran = run(&answering(&answer), operation, &input).await;
        if matches!(operation, "rank" | "answers") {
            let refused = ran.expect_err("a page that is not there");
            let sentence = "Data supplier did not complete this task (status 40102).";
            assert_eq!(refused.log, sentence, "{operation}");
            continue;
        }
        let ran = ran.expect("an answer without rows");
        let [receipt] = &ran.observations[..] else {
            panic!("{operation}: {ran:?}");
        };
        let details = receipt.details.clone().unwrap_or_default();
        let of_receipt = |name: &str| details.get(name).cloned().unwrap_or_default();
        assert_eq!(of_receipt("returnedRows"), json!(0), "{operation}");
        if !is_of_the_index(operation) {
            assert_eq!(of_receipt("totalMatchingRows"), json!(0), "{operation}");
        }
        assert_eq!(ran.recommendations, [], "{operation}");
        let cost = ran.cost.expect("a cost");
        assert_eq!(json!(cost), json!({ "amount": 0.02, "currency": "USD" }));
    }
}

/// A search whose second page did not come is paid for the first one. Nobody may read it as "not among the results".
#[tokio::test]
async fn a_search_with_missing_pages_keeps_what_it_found() {
    let found = |site: &str| {
        let row = json!({ "type": "organic", "rank_group": 1, "url": format!("https://{site}/") });
        let result = json!([{ "items": [row] }]);
        let task = json!({ "id": "task-1", "status_code": 40106, "result": result, "cost": 0.002 });
        json!({ "status": 200, "json": { "status_code": 20000, "tasks": [task] } })
    };
    let site = sample_project().domain;
    for (site, state) in [
        (site.as_str(), "found"),
        ("other.example", "partial result list"),
    ] {
        let supplier = answering(&found(site));
        let ran = run(&supplier, "rank", &json!({ "keyword": "salons" })).await;
        let ran = ran.expect("what was found");
        let details = ran.observations[0].details.clone().unwrap_or_default();
        assert_eq!(details["state"], json!(state), "{site}");
        assert_eq!(details["suppliedRows"], Value::Null, "{site}");
        assert!(ran.cost.is_some(), "{site}");
        assert_eq!(ran.recommendations, [], "{site}");
    }
    let supplier = answering(&found("other.example"));
    let refused = run(&supplier, "domain", &json!({})).await;
    refused.expect_err("a supplier of figures sends no pages");
}

/// What a model says when it wrote this many tokens, for a project with this domain.
async fn answer(domain: &str, written: u64) -> RunResult {
    let section = json!({ "text": "Ask at the town hall.", "annotations": [] });
    let result = json!([{ "output_tokens": written, "items": [{ "sections": [section] }] }]);
    let supplier = answering(&done(&result));
    let provider = provider(host(&supplier).build());
    let input = json!({ "prompt": "Which salon is open?", "engine": "claude", "model": "a-model", "brand": "Salon Rosa" });
    let mut asked = request("answers", &input);
    asked.project.domain = domain.to_owned();
    let ran = provider.run(&call(), asked).await;
    ran.expect("an answer")
}

#[tokio::test]
async fn a_brand_is_missing_only_from_an_answer_that_is_whole() {
    let mentioned = |ran: &RunResult| json!(ran.observations[1].value);
    let whole = answer("example.com", 2_047).await;
    let cut = answer("example.com", 2_048).await;
    assert_ne!(mentioned(&whole), Value::Null, "{whole:?}");
    assert_eq!(mentioned(&cut), Value::Null, "{cut:?}");
}

#[tokio::test]
async fn a_project_without_a_site_learns_what_a_model_answers() {
    let without = answer("", 10).await;
    let with = answer("example.com", 10).await;
    let brand = |ran: &RunResult| json!(ran.observations[1].value);
    assert_eq!(brand(&without), brand(&with));
}
