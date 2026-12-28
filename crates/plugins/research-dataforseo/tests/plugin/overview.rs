// SPDX-License-Identifier: Apache-2.0
//! The overview of a few keywords: what the old app asked and answered, whose account asks, and that a question is never
//! sent twice.

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_core::contract::{Answer, CallWorkspace, Failure};
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::host::Credentials;
use ever_pinler_plugin_api::outbound::Redirects;
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_research_dataforseo::DataForSeo;
use ever_pinler_research_provider_api::{KeywordOverview, KeywordOverviewRequest, KeywordSupplier};
use ever_pinler_test_utils::two_workspaces;
use serde_json::{Value, json};

use crate::support::{
    LOGIN, PASSWORD, answering, assert_asked_as, call, calls_of, host, provider, supplier_of,
};

const OLD: &str = include_str!("../../../../../tests/golden/extensions/old-keyword-overview.json");
const OLD_FREE_TOOL: &str =
    include_str!("../../../../../tests/golden/extensions/old-api-public-tools.json");

fn asked_for(keywords: &[&str]) -> KeywordOverviewRequest {
    let keywords = keywords.iter().map(|keyword| (*keyword).to_owned());
    KeywordOverviewRequest {
        keywords: keywords.collect(),
        market: "GB".to_owned(),
        language: "en".to_owned(),
    }
}

async fn ask(supplier: &Arc<Recorded>, request: KeywordOverviewRequest) -> Answer<KeywordOverview> {
    let provider = provider(host(supplier).build());
    let keywords = KeywordSupplier::of(provider, &call()).await;
    let keywords = keywords.expect("a supplier with an overview");
    keywords.overview(&call(), request).await
}

/// Puts one answer of the supplier through the overview of the keyword `salons`.
async fn read(answer: Value) -> Answer<KeywordOverview> {
    let supplier = answering(&json!({ "status": 200, "json": answer }));
    ask(&supplier, asked_for(&["salons"])).await
}

fn done(result: &Value) -> Value {
    json!({ "status_code": 20000, "tasks": [{ "status_code": 20000, "cost": 0.01, "result": result }] })
}

#[tokio::test]
async fn it_asks_and_answers_what_the_old_app_did() {
    let mut calls = calls_of(OLD, "keywordOverview");
    calls.extend(calls_of(OLD_FREE_TOOL, "keywordOverview"));
    assert_eq!(calls.len(), 3);
    for (test, recorded) in calls {
        let supplier = supplier_of(&recorded);
        let input = &recorded["input"];
        let request = json!({
            "keywords": input[0],
            "market": input[1]["market"],
            "language": input[1]["language"],
        });
        let request = serde_json::from_value(request).expect("a request");
        let answer = ask(&supplier, request).await;
        assert_asked_as(&recorded, &supplier, &test);
        if recorded.get("output").is_some() {
            let answer = serde_json::to_value(answer.expect("figures")).expect("JSON");
            assert_eq!(answer, recorded["output"], "{test}");
        } else {
            let refused = answer.expect_err("a refusal");
            assert_eq!(refused.code, "invalid_input", "{test}");
        }
    }
}

#[tokio::test]
async fn a_question_whose_answer_is_lost_is_not_asked_again() {
    for reason in ["connection_closed", "timed_out"] {
        let supplier = answering(&json!({ "reason": reason }));
        let lost = ask(&supplier, asked_for(&["salons"])).await;
        let lost = lost.expect_err("no answer");
        let end = (lost.code.as_ref(), lost.kind);
        assert_eq!(end, ("outcome_unknown", Failure::Permanent), "{reason}");
        assert_eq!(supplier.asked().len(), 1, "{reason}");
    }
    let supplier = answering(&json!({ "status": 503, "json": {} }));
    let busy = ask(&supplier, asked_for(&["salons"])).await;
    assert_eq!(busy.expect_err("a busy supplier").kind, Failure::Retry);
    assert_eq!(supplier.asked().len(), 1);
}

#[tokio::test]
async fn it_waits_half_a_minute_and_follows_no_redirect() {
    let supplier = answering(&json!({ "status": 200, "json": done(&json!([])) }));
    let answer = ask(&supplier, asked_for(&["salons"])).await;
    answer.expect("an answer without rows");
    let [request] = &supplier.asked()[..] else {
        panic!("one request");
    };
    assert_eq!(request.options.timeout_ms, 30_000);
    assert_eq!(request.options.redirects, Redirects::Refuse);
}

#[tokio::test]
async fn the_account_of_a_workspace_never_pays_for_an_overview() {
    let supplier = Arc::new(Recorded::default());
    let [acme, _] = two_workspaces();
    let workspace = CallWorkspace {
        id: acme.id,
        kind: acme.kind,
    };
    let provider = provider(host(&supplier).workspace(workspace).build());
    let refused = provider
        .keyword_overview(&call(), asked_for(&["salons"]))
        .await;
    let refused = refused.expect_err("a refusal");
    assert_eq!(
        (refused.kind, &*refused.code),
        (Failure::Permanent, "operators_account_only")
    );
    assert_eq!(supplier.asked().len(), 0);
}

#[tokio::test]
async fn a_market_and_a_language_are_needed() {
    let supplier = Arc::new(Recorded::default());
    let mut nowhere = asked_for(&["salons"]);
    nowhere.market = " ".to_owned();
    let mut in_no_language = asked_for(&["salons"]);
    in_no_language.language = " ".to_owned();
    let place = "A market or supplier location code is required.";
    let language = "A language is required.";
    for (request, sentence) in [(nowhere, place), (in_no_language, language)] {
        let refused = ask(&supplier, request).await.expect_err("a refusal");
        assert_eq!((&*refused.code, &*refused.log), ("invalid_input", sentence));
    }
    assert_eq!(supplier.asked().len(), 0);
}

#[tokio::test]
async fn a_keyword_without_rows_keeps_empty_figures() {
    for nothing in [
        done(&Value::Null),
        done(&json!([])),
        done(&json!([{ "items": null }])),
        done(&json!([{ "items": [{ "keyword": "another" }, "note", { "keyword": 7 }] }])),
        json!({ "status_code": 20000, "tasks": [{ "status_code": 40102 }] }),
    ] {
        let answer = read(nothing.clone()).await.expect("an answer");
        let answer = serde_json::to_value(&answer.keywords).expect("JSON");
        let empty = json!([{
            "keyword": "salons",
            "difficulty": null,
            "searchVolume": null,
            "competition": null,
            "competitionLevel": null,
            "cpc": null,
        }]);
        assert_eq!(answer, empty, "{nothing}");
    }
}

#[tokio::test]
async fn a_figure_of_another_type_is_left_out_and_zero_stays() {
    let item = json!({
        "keyword": "SALONS",
        "keyword_info": { "search_volume": 0, "competition": "high", "competition_level": "", "cpc": 7.0 },
        "keyword_properties": { "keyword_difficulty": null },
    });
    let answer = read(done(&json!([{ "items": [item] }]))).await;
    let answer = serde_json::to_string(&answer.expect("figures")).expect("JSON");
    let expected = r#"{"keywords":[{"keyword":"salons","difficulty":null,"searchVolume":0,"competition":null,"competitionLevel":null,"cpc":7}],"cost":0.01}"#;
    assert_eq!(answer, expected);
}

#[tokio::test]
async fn neither_an_error_nor_the_debug_form_of_the_plugin_shows_the_account() {
    let echo = format!("{LOGIN} {PASSWORD}");
    let task = json!({ "status_code": 40501, "status_message": echo });
    let refused = read(json!({ "status_code": 20000, "tasks": [task] })).await;
    let refused = format!("{:?}", refused.expect_err("a failure"));
    let supplier = answering(&json!({ "status": 401, "json": { "status_message": echo } }));
    let halted = ask(&supplier, asked_for(&["salons"])).await;
    let halted = format!("{:?}", halted.expect_err("a refused account"));
    let handle = format!("{:?}", host(&supplier).build());
    for shown in [refused, halted, handle] {
        assert!(!shown.contains(LOGIN), "{shown}");
        assert!(!shown.contains(PASSWORD), "{shown}");
    }
}

#[tokio::test]
async fn half_an_account_is_not_an_account() {
    let supplier = Arc::new(Recorded::default());
    for (login, password) in [("made-up", ""), ("", "made-up")] {
        let account = [("login", login), ("password", password)];
        let account = account.map(|(name, value)| (name.to_owned(), Secret::new(value)));
        let account = Credentials::new(BTreeMap::from(account));
        let half = host(&supplier).credentials(account).build();
        let refused = DataForSeo.configured(&half).expect_err("half an account");
        assert_eq!(
            (refused.kind, &*refused.code),
            (Failure::Halt, "not_configured")
        );
    }
    DataForSeo
        .configured(&host(&supplier).build())
        .expect("a whole account");
}
