// SPDX-License-Identifier: Apache-2.0
//! The plugin keeps the rules of a research provider.
#![expect(
    clippy::expect_used,
    reason = "the helpers of a test stop it where it fails"
)]

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Failure};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Verified};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_research_serpapi::{KEY_FIELD, KEY_REFUSED, ResearchSerpApi, STORED_ID};
use ever_pinler_research_provider_api::old_shape::old_provider;
use ever_pinler_research_provider_api::testing::conformance::{self, Bench, Case, Ran};
use ever_pinler_research_provider_api::{Plan, ResearchProvider, RunResult};
use ever_pinler_supplier_evidence::testing::{host_with, old_listing, provider_with};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::{Map, Value, json};

const SEARCHES: &str = include_str!("searches.json");
const ACCOUNT: &str = include_str!("account.json");

struct SerpBench(Arc<Recorded>);

impl SerpBench {
    fn new() -> Self {
        Self(Arc::new(Recorded::from_files(&[SEARCHES])))
    }

    /// What a run ends with, and how many searches it took.
    async fn run(&self, operation: &str, input: Value) -> (Answer<RunResult>, usize) {
        let [workspace, _] = two_workspaces();
        let request = Case::new("a search", operation, input).request;
        let answer = self.provider().run(&call_in(&workspace), request).await;
        (answer, self.0.asked().len())
    }
}

fn result(value: Value) -> Ran {
    Ran::Result(serde_json::from_value::<RunResult>(value).expect("a result"))
}

fn a_rank() -> Case {
    let details = json!({
        "market": "GB", "country": "gb", "language": "en", "device": "desktop",
        "supplierSearchId": "0123456789abcdef01234567", "observedAt": "2026-12-20T10:00:00Z",
        "supplierRequests": 1, "searchSubmissions": 1, "archiveReads": 0, "freshness": "cache permitted",
        "returned": 2, "suppliedRows": 2, "state": "found",
    });
    let rank = json!({
        "kind": "rank", "label": "salon booking", "value": 2, "url": "https://salon.example.com/booking",
        "details": details,
    });
    let first = json!({
        "kind": "organic-result", "label": "Other", "value": 1, "url": "https://other.example.org/", "details": {},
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
            "engine": "google_ai_mode", "method": "search-surface", "status": "no answer returned",
            "prompt": "Which salon?", "market": "GB", "language": "en",
        },
    });
    let receipt = json!({
        "kind": "collection-receipt", "label": "Supplier requests", "value": 1,
        "details": {
            "engine": "google_ai_mode", "market": "GB", "language": "en", "receipts": [{ "archiveReads": 0 }],
            "plannedCalls": 1, "attemptedCalls": 1, "searchSubmissions": 1, "archiveReads": 0,
        },
    });
    let input = json!({ "prompt": "Which salon?", "engine": "google_ai_mode" });
    Case::new("a question without an answer", "answers", input)
        .plans(Plan::per_call(1))
        .runs(result(
            json!({ "observations": [missing, receipt], "recommendations": [] }),
        ))
}

fn refused_inputs() -> [Case; 10] {
    let overview =
        json!({ "prompt": "Which salon?", "engine": "google_ai_overview", "country": "Spain" });
    let device = json!({ "keyword": "salon booking", "device": "tablet", "freshness": "new" });
    let no_video = json!({ "video": "https://example.com/video", "language": "english" });
    [
        Case::new("no keyword", "rank", json!({ "device": "tablet" })).refuses("Keyword must be filled in."),
        Case::new("two wrong choices", "rank", device).refuses(
            "Device: choose one of desktop, mobile. Result freshness: choose one of allow cached results, request fresh results.",
        ),
        Case::new("a country in words", "answers", overview)
            .refuses("Country code (if different from project): enter a two-letter country code."),
        Case::new("a long keyword", "rank", json!({ "keyword": "a".repeat(701) }))
            .refuses("Keyword: use at most 700 characters."),
        Case::new("a wrong seed", "keywords", json!({ "keyword": "salon", "country": "Spain" }))
            .refuses("Choose a two-letter country for autocomplete."),
        Case::new("a long phrase", "videos", json!({ "query": "a".repeat(201) }))
            .refuses("Search phrase: use at most 200 characters."),
        Case::new("videos of a country in words", "videos", json!({ "query": "salon", "country": "Spain" }))
            .refuses("Country code (defaults to the project country): enter a two-letter country code."),
        Case::new("news of a country in words", "news", json!({ "query": "salon", "country": "Spain" }))
            .refuses("Country code (defaults to the project country): enter a two-letter country code."),
        Case::new("an unknown order", "news", json!({ "query": "salon", "order": "oldest first" }))
            .refuses("Order: choose one of most relevant, newest first."),
        Case::new("no video and no language", "transcript", no_video).refuses(
            "Paste the address of a YouTube video, such as https://www.youtube.com/watch?v=... Caption language code (defaults to the project language): enter a code such as en or pt-BR.",
        ),
    ]
}

#[async_trait]
impl Bench for SerpBench {
    fn provider(&self) -> Arc<dyn ResearchProvider> {
        let account = BTreeMap::from([(KEY_FIELD.to_owned(), "made-up-key".to_owned())]);
        let supplier = Arc::clone(&self.0);
        provider_with(&ResearchSerpApi, &account, &Map::new(), supplier).expect("a provider")
    }

    fn manifest(&self) -> Manifest {
        ResearchSerpApi.manifest()
    }

    fn cases(&self) -> Vec<Case> {
        let failing = |name: &str, keyword: &str, kind| {
            Case::new(name, "rank", json!({ "keyword": keyword }))
                .plans(Plan::PER_RUN)
                .runs(Ran::Fails(kind))
        };
        let overview = json!({ "prompt": "Which salon?", "engine": "google_ai_overview" });
        let mut cases = vec![
            a_rank(),
            a_question_without_an_answer(),
            Case::new("an overview", "answers", overview).plans(Plan::per_call(2)),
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
    conformance::provider(&SerpBench::new()).await;
}

/// Down to the labels.
#[test]
fn it_offers_what_the_old_provider_offered() {
    let registries = include_str!("../../../../tests/golden/extensions/registries.json");
    let listed = old_provider(&ResearchSerpApi.manifest(), false, &|_| Vec::new());
    assert_eq!(listed, old_listing(registries, STORED_ID));
}

/// A search without the supplier's cache takes longer than the time most suppliers have.
/// The clock stands still, or some of the time would be gone.
#[tokio::test(start_paused = true)]
async fn a_search_has_five_minutes() {
    let bench = SerpBench::new();
    let [workspace, _] = two_workspaces();
    let provider = bench.provider();
    let answer = provider.run(&call_in(&workspace), a_rank().request).await;
    assert!(answer.is_ok());
    let asked = bench.0.asked();
    let times: Vec<u64> = asked.iter().map(|one| one.options.timeout_ms).collect();
    assert_eq!(times, [300_000]);
}

/// The supplier writes it as an error, although the search was made and paid for. The first finding says it.
#[tokio::test]
async fn a_search_without_results_is_a_finding() {
    let phrase = json!({ "query": "zxqv" });
    let question = json!({ "prompt": "zxqv", "engine": "google_ai_mode" });
    for (operation, input, count, detail, says) in [
        (
            "rank",
            json!({ "keyword": "zxqv" }),
            Value::Null,
            "state",
            json!("empty result list"),
        ),
        (
            "answers",
            question,
            Value::Null,
            "status",
            json!("no answer returned"),
        ),
        (
            "news",
            phrase.clone(),
            json!(0),
            "searchSubmissions",
            json!(1),
        ),
        ("videos", phrase, json!(0), "searchSubmissions", json!(1)),
        (
            "keywords",
            json!({ "keyword": "zxqv" }),
            json!(0),
            "returned",
            json!(0),
        ),
    ] {
        let (answer, searches) = SerpBench::new().run(operation, input).await;
        let found = answer.expect(operation);
        let first = json!(found.observations[0]);
        assert_eq!(
            (&first["value"], &first["details"][detail]),
            (&count, &says),
            "{operation}"
        );
        assert_eq!(
            (found.recommendations.len(), searches),
            (0, 1),
            "{operation}"
        );
    }
}

/// It was announced, so it is there. Only its text did not come.
#[tokio::test]
async fn an_announced_overview_that_does_not_come_is_no_absence() {
    let input = json!({ "prompt": "an announced overview", "engine": "google_ai_overview" });
    let (answer, searches) = SerpBench::new().run("answers", input).await;
    let error = answer.expect_err("a failure");
    assert_eq!(error.kind, Failure::Permanent);
    assert_eq!(error.code, "unreadable_answer");
    assert_eq!(searches, 2);
}

#[tokio::test]
async fn a_rank_for_another_spelling_says_so() {
    for (keyword, shown_for) in [("salonn", json!("salon")), ("salon booking", Value::Null)] {
        let input = json!({ "keyword": keyword });
        let (answer, _) = SerpBench::new().run("rank", input).await;
        let rank = json!(answer.expect("a result").observations[0]);
        assert_eq!(rank["label"], keyword);
        assert_eq!(rank["details"]["resultsShownFor"], shown_for);
    }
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
        let host = host_with(&ResearchSerpApi, &account, &Map::new(), supplier.clone());
        let found = ResearchSerpApi.verify(host).await;
        let found = found.map_err(|error| {
            assert!(!format!("{error:?}").contains(key));
            error.code.into_owned()
        });
        assert_eq!(found, expected, "{key}");
        assert_eq!(supplier.asked().len(), 1, "{key}");
    }
}
