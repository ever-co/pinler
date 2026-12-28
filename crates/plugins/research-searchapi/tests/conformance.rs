// SPDX-License-Identifier: Apache-2.0
//! The plugin keeps the rules of a research provider, and sends every paid search once.
#![expect(
    clippy::expect_used,
    reason = "the helpers of a test stop it where it fails"
)]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Failure};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Verified};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_research_searchapi::{KEY_FIELD, KEY_REFUSED, ResearchSearchApi, STORED_ID};
use ever_pinler_research_provider_api::old_shape::old_provider;
use ever_pinler_research_provider_api::testing::conformance::{self, Bench, Case, Ran};
use ever_pinler_research_provider_api::{Plan, ResearchProvider, RunResult};
use ever_pinler_supplier_evidence::testing::{host_with, old_listing, provider_with};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::{Map, Value, json};
use tokio::time::Instant;

const SEARCHES: &str = include_str!("searches.json");
const ACCOUNT: &str = include_str!("account.json");

struct SearchBench(Arc<Recorded>);

impl SearchBench {
    fn new() -> Self {
        Self(Arc::new(Recorded::from_files(&[SEARCHES])))
    }

    async fn run(&self, operation: &str, input: Value) -> Answer<RunResult> {
        let [workspace, _] = two_workspaces();
        let request = Case::new("a search", operation, input).request;
        self.provider().run(&call_in(&workspace), request).await
    }

    /// The engine and the time limit of every request.
    fn asked(&self) -> Vec<(String, u64)> {
        let asked = self.0.asked();
        let requests = asked.iter().map(|request| {
            let mut parameters = request.url.query_pairs();
            let engine = parameters.find(|(name, _)| name == "engine");
            let (_, engine) = engine.expect("the engine of a request");
            (engine.into_owned(), request.options.timeout_ms)
        });
        requests.collect()
    }
}

fn result(value: Value) -> Ran {
    Ran::Result(serde_json::from_value::<RunResult>(value).expect("a result"))
}

fn grid(size: &str) -> Value {
    json!({
        "keyword": "salon", "placeId": "place-1", "latitude": 41.39, "longitude": 2.17, "gridSize": size,
    })
}

fn a_rank() -> Case {
    let details = json!({
        "market": "GB", "language": "en", "device": "desktop", "supplierSearchId": "search-1",
        "observedAt": "2026-12-20T10:00:00Z", "supplierRequests": 1, "searchSubmissions": 1,
        "returned": 2, "suppliedRows": 2, "state": "found",
    });
    let rank = json!({
        "kind": "rank", "label": "salon booking", "value": 2, "url": "https://salon.example.com/booking",
        "details": details,
    });
    let first = json!({
        "kind": "organic-result", "label": "Other", "value": 1, "url": "https://other.example.org/",
        "details": { "snippet": "" },
    });
    let second = json!({
        "kind": "organic-result", "label": "Salon", "value": 2, "url": "https://salon.example.com/booking",
        "details": { "snippet": "Book a chair." },
    });
    Case::new("a rank", "rank", json!({ "keyword": " salon booking " }))
        .plans(Plan::PER_RUN)
        .runs(result(
            json!({ "observations": [rank, first, second], "recommendations": [] }),
        ))
}

fn a_question_without_an_answer() -> Case {
    let missing = json!({
        "kind": "answer-availability", "label": "Which salon?", "value": null,
        "details": {
            "prompt": "Which salon?", "engine": "google_ai_mode", "method": "search-surface", "market": "GB",
            "language": "en", "status": "no answer returned", "supplierSearchId": "search-3",
        },
    });
    Case::new(
        "a question without an answer",
        "answers",
        json!({ "prompt": "Which salon?" }),
    )
    .plans(Plan::per_call(1))
    .runs(result(
        json!({ "observations": [missing], "recommendations": [] }),
    ))
}

fn refused_inputs() -> [Case; 7] {
    let far = json!({
        "keyword": "", "placeId": "two ids", "latitude": 85, "longitude": 181, "gridSize": "5x5",
        "spacingMeters": 99, "zoom": 15.5,
    });
    let country = json!({ "prompt": "Which salon?", "engine": "chatgpt", "country": "Spain" });
    [
        Case::new("no keyword", "rank", json!({ "device": "tablet" })).refuses("Keyword must be filled in."),
        Case::new("a wrong device", "rank", json!({ "keyword": "salon", "device": "watch" }))
            .refuses("Device: choose one of desktop, mobile, tablet."),
        Case::new("another assistant", "answers", json!({ "prompt": "Which salon?", "engine": "other" })).refuses(
            "Answer surface (defaults to Google AI Mode): choose one of google_ai_mode, chatgpt, gemini.",
        ),
        Case::new("a country in words", "answers", country)
            .refuses("Choose a two-letter country for this answer surface."),
        Case::new("a long keyword", "rank", json!({ "keyword": "a".repeat(701) }))
            .refuses("Keyword: use at most 700 characters."),
        Case::new("a wrong seed", "keywords", json!({ "keyword": "salon", "country": "Spain" }))
            .refuses("Choose a two-letter country for autocomplete."),
        Case::new("a wrong grid", "local-grid", far).refuses(
            "Check the local grid inputs: keyword, placeId, latitude, longitude, gridSize, spacingMeters, zoom.",
        ),
    ]
}

#[async_trait]
impl Bench for SearchBench {
    fn provider(&self) -> Arc<dyn ResearchProvider> {
        let account = BTreeMap::from([(KEY_FIELD.to_owned(), "made-up-key".to_owned())]);
        let supplier = Arc::clone(&self.0);
        provider_with(&ResearchSearchApi, &account, &Map::new(), supplier).expect("a provider")
    }

    fn manifest(&self) -> Manifest {
        ResearchSearchApi.manifest()
    }

    fn cases(&self) -> Vec<Case> {
        let failing = |name: &str, keyword: &str, kind| {
            Case::new(name, "rank", json!({ "keyword": keyword }))
                .plans(Plan::PER_RUN)
                .runs(Ran::Fails(kind))
        };
        let mut cases = vec![
            a_rank(),
            a_question_without_an_answer(),
            Case::new("one point", "local-grid", grid("1x1")).plans(Plan::per_call(1)),
            Case::new("nine points", "local-grid", grid("3x3")).plans(Plan::per_call(9)),
            Case::new("phrases", "keywords", json!({ "keyword": "salon" }))
                .plans(Plan::per_call(1)),
            failing("no account", "no account", Failure::Halt),
            failing("a broken connection", "a broken line", Failure::Permanent),
        ];
        cases.extend(refused_inputs());
        cases
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_provider() {
    conformance::provider(&SearchBench::new()).await;
}

/// Down to the labels.
#[test]
fn it_offers_what_the_old_provider_offered() {
    let registries = include_str!("../../../../tests/golden/extensions/registries.json");
    let listed = old_provider(&ResearchSearchApi.manifest(), false, &|_| Vec::new());
    assert_eq!(listed, old_listing(registries, STORED_ID));
}

#[tokio::test]
async fn a_lost_answer_sends_nothing_again() {
    let bench = SearchBench::new();
    let answer = bench
        .run("rank", json!({ "keyword": "a broken line" }))
        .await;
    assert_eq!(answer.expect_err("a failure").code, "outcome_unknown");
    assert_eq!(bench.asked(), [("google".to_owned(), 90_000)]);
}

/// The search was paid for, so its result stays when the free lookup behind it fails.
#[tokio::test(start_paused = true)]
async fn a_lookup_that_fails_keeps_the_search() {
    let bench = SearchBench::new();
    let start = Instant::now();
    let answer = bench.run("rank", json!({ "keyword": "hidden page" })).await;
    let rank = json!(answer.expect("a result").observations[0]);
    assert_eq!(
        start.elapsed(),
        Duration::from_secs(4),
        "the pause the supplier asked for"
    );
    assert_eq!(rank["value"], Value::Null, "nobody knows whose page it is");
    let lookup = json!({
        "wrappedRows": 1, "resolvedRows": 0, "unresolvedRows": 1, "attemptedTokens": 1, "freeLookupRequests": 2,
    });
    assert_eq!(rank["details"]["linkResolution"], lookup);
    assert_eq!(rank["details"]["supplierRequests"], 3);
    let lookup = || ("google_resolve".to_owned(), 15_000);
    let search = ("google".to_owned(), 90_000);
    assert_eq!(bench.asked(), [search, lookup(), lookup()]);
}

/// The points before a lost answer keep what they showed, and the ones behind it are not paid for.
#[tokio::test]
async fn a_grid_stops_at_the_first_lost_answer() {
    let bench = SearchBench::new();
    let answer = bench.run("local-grid", grid("3x3")).await;
    let told = answer.expect("a result").observations;
    let mut told = told.iter().map(|observation| json!(observation));
    let coverage = told.next().expect("the whole grid");
    assert_eq!(coverage["value"], "partial");
    assert_eq!(coverage["details"]["plannedCalls"], 9);
    assert_eq!(coverage["details"]["attemptedCalls"], 3);
    let states = told.map(|point| point["details"]["state"].clone());
    let states: Vec<Value> = states.collect();
    let expected = [vec!["ranked"; 2], vec!["unknown"], vec!["not attempted"; 6]].concat();
    assert_eq!(states, expected);
    assert_eq!(bench.asked().len(), 3);
}

/// The supplier writes it as an error, although the search was made and paid for.
#[tokio::test]
async fn a_search_without_results_is_a_finding() {
    let keyword = json!({ "keyword": "zxqv" });
    for (operation, count, detail, says) in [
        ("rank", Value::Null, "state", json!("empty result list")),
        ("keywords", json!(0), "returned", json!(0)),
    ] {
        let bench = SearchBench::new();
        let answer = bench.run(operation, keyword.clone()).await;
        let first = json!(answer.expect(operation).observations[0]);
        assert_eq!(
            (&first["value"], &first["details"][detail]),
            (&count, &says),
            "{operation}"
        );
        assert_eq!(bench.asked().len(), 1, "{operation}");
    }
}

/// A map without businesses is a map without this one, so the other points are looked at as well.
#[tokio::test]
async fn an_empty_map_does_not_stop_the_grid() {
    let bench = SearchBench::new();
    let mut input = grid("3x3");
    input["keyword"] = json!("zxqv");
    let told = json!(
        bench
            .run("local-grid", input)
            .await
            .expect("a result")
            .observations
    );
    let told = told.as_array().expect("a list");
    let (coverage, points) = told.split_first().expect("the whole grid");
    assert_eq!(coverage["value"], "complete");
    assert_eq!(points.len(), 9);
    for point in points {
        assert_eq!(point["details"]["state"], "absent on returned page");
        assert_eq!(point["details"]["returnedListings"], 0);
    }
    assert_eq!(bench.asked().len(), 9);
}

/// One question that costs no search. What the supplier says is never repeated, because it can name the key.
#[tokio::test]
async fn a_saved_key_is_checked_without_a_search() {
    let works = Ok(Verified::Works { note: None });
    let sentence = KEY_REFUSED.to_owned();
    let refused = Ok(Verified::Refused { sentence });
    for (key, expected) in [
        ("made-up-key", works),
        ("revoked-key", refused),
        ("late-key", Err("supplier_busy".to_owned())),
    ] {
        let supplier = Arc::new(Recorded::from_files(&[ACCOUNT]));
        let account = BTreeMap::from([(KEY_FIELD.to_owned(), key.to_owned())]);
        let host = host_with(&ResearchSearchApi, &account, &Map::new(), supplier.clone());
        let found = ResearchSearchApi.verify(host).await;
        let found = found.map_err(|error| {
            assert!(!format!("{error:?}").contains(key));
            error.code.into_owned()
        });
        assert_eq!(found, expected, "{key}");
        assert_eq!(supplier.asked().len(), 1, "{key}");
    }
}
