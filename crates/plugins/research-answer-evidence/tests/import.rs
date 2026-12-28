// SPDX-License-Identifier: Apache-2.0
//! The import keeps the rules of a research provider, reads every recorded answer as the old one did, and says in plain
//! words what it cannot take.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::Arc;

use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_research_answer_evidence::{
    ANSWERS, AnswerImport, ResearchAnswerEvidence, STORED_AS,
};
use ever_pinler_research_provider_api::old_shape::old_provider;
use ever_pinler_research_provider_api::testing::conformance::{
    self, Bench, Case, Ran, sample_project,
};
use ever_pinler_research_provider_api::{ProviderClient, ResearchProvider, RunRequest, RunResult};
use ever_pinler_supplier_evidence::testing::{
    differences, golden_plans, old_calls, old_listing, plan_differences,
};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::{Value, json};

const RECORDINGS: [&str; 4] = [
    include_str!("../../../../tests/golden/extensions/old-citation-evidence.json"),
    include_str!("../../../../tests/golden/extensions/old-numbered-citations.json"),
    include_str!("../../../../tests/golden/extensions/old-providers.json"),
    include_str!("../../../../tests/golden/extensions/old-search-surface-evidence.json"),
];
const PLANS: &str = include_str!("../../../../tests/golden/extensions/plan.json");
const LISTS: &str = include_str!("../../../../tests/golden/extensions/registries.json");

/// What a person must fill in, and these values beside it or in its place.
fn form(others: Value) -> Value {
    let mut form =
        json!({ "prompt": "Where can I book?", "engine": "A chat", "answer": "Book at Salon." });
    let others: serde_json::Map<String, Value> =
        serde_json::from_value(others).expect("the values of a form");
    let members = form.as_object_mut().expect("an object");
    members.extend(others);
    form
}

async fn read(input: Value) -> RunResult {
    let [workspace, _] = two_workspaces();
    let request = RunRequest {
        operation: ANSWERS.to_owned(),
        input: serde_json::from_value(input).expect("the values of a form"),
        project: sample_project(),
    };
    let client = ProviderClient::new(Arc::new(AnswerImport), &ResearchAnswerEvidence.manifest());
    let result = client.run(&call_in(&workspace), request, true).await;
    result.expect("a result")
}

/// How complete the list of sources is, as the last finding says it.
fn coverage(result: &RunResult) -> Value {
    let result = json!(result);
    let rows = result["observations"].as_array().expect("the findings");
    rows.last().expect("a finding")["details"]["coverage"].clone()
}

struct ImportBench;

impl Bench for ImportBench {
    fn provider(&self) -> Arc<dyn ResearchProvider> {
        Arc::new(AnswerImport)
    }

    fn manifest(&self) -> Manifest {
        ResearchAnswerEvidence.manifest()
    }

    fn cases(&self) -> Vec<Case> {
        let refused = [
            (
                json!({ "prompt": " " }),
                "Buyer question must be filled in.",
            ),
            (
                json!({ "engine": null }),
                "Observed answer engine must be filled in.",
            ),
            (
                json!({ "answer": " \n" }),
                "Captured answer must be filled in.",
            ),
            (
                json!({ "prompt": "?".repeat(4_001) }),
                "Buyer question: use at most 4000 characters.",
            ),
            (
                json!({ "engine": "a".repeat(101) }),
                "Observed answer engine: use at most 100 characters.",
            ),
            (json!({ "answer": 7 }), "Captured answer: enter a text."),
            (
                json!({ "answer": "a".repeat(200_001) }),
                "Captured answer: use at most 200000 characters.",
            ),
            (
                json!({ "model": "a".repeat(201), "brand": "a".repeat(201) }),
                "Observed model (if supplied by the engine): use at most 200 characters. Brand name to match: use at \
                 most 200 characters.",
            ),
            (
                json!({ "citations": "a".repeat(80_001) }),
                "Citation URLs (one per line): use at most 80000 characters.",
            ),
            (
                json!({ "citations": vec!["https://example.com/"; 301] }),
                "Citation URLs (one per line): use at most 300 sources.",
            ),
            (
                json!({ "citations": "http://a.b\n".repeat(301) }),
                "Citation URLs (one per line): use at most 300 sources.",
            ),
            (
                json!({ "citations": true }),
                "Citation URLs (one per line): enter a text.",
            ),
            (
                json!({ "observedAt": "2026-12-08 09:00" }),
                "Observation time (ISO 8601): enter a date and a time with its offset, such as 2026-12-08T09:00:00Z.",
            ),
        ];
        let refused = refused.into_iter();
        let refused = refused.map(|(input, why)| Case::new(why, ANSWERS, form(input)).refuses(why));
        let sized = json!({
            "prompt": "\u{1f600}".repeat(4_000), "engine": "a".repeat(100), "model": "a".repeat(200),
            "answer": "a".repeat(200_000), "citations": vec!["https://example.com/"; 300], "brand": "a".repeat(200),
            "observedAt": "2026-12-08T09:00:00+01:00",
        });
        let details = json!({
            "engine": "A chat", "method": "import", "prompt": "Where can I book?", "market": "GB", "language": "en",
        });
        let with = |others: Value| {
            let mut details = details.clone();
            let members = details.as_object_mut().expect("an object");
            members.extend(others.as_object().expect("an object").clone());
            details
        };
        let result = json!({
            "observations": [
                { "kind": "answer", "label": "Where can I book?", "value": "Book at Salon.", "details": details },
                {
                    "kind": "mention", "label": "Salon", "value": 1,
                    "details": with(json!({ "match": "case-insensitive literal phrase" })),
                },
                {
                    "kind": "cited-pages", "label": "Distinct project URLs cited", "value": null,
                    "details": with(json!({ "coverage": "not supplied", "invalidSources": 0 })),
                },
            ],
            "recommendations": [],
        });
        let result = serde_json::from_value(result).expect("a result");
        let short = Case::new(
            "the fewest fields",
            ANSWERS,
            form(json!({ "brand": " Salon " })),
        );
        let accepted = [
            Case::new("every field at its limit", ANSWERS, sized),
            short.runs(Ran::Result(result)),
        ];
        accepted.into_iter().chain(refused).collect()
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_research_provider() {
    conformance::provider(&ImportBench).await;
}

#[test]
fn it_describes_itself_as_the_old_one() {
    let manifest = ResearchAnswerEvidence.manifest();
    let described = old_provider(&manifest, true, &|_| Vec::new());
    assert_eq!(described, old_listing(LISTS, STORED_AS));
}

#[tokio::test]
async fn every_recorded_import_reads_as_before() {
    let calls = old_calls(&RECORDINGS, STORED_AS);
    assert_eq!(calls.len(), 15);
    let different = differences(&ResearchAnswerEvidence, &calls).await;
    assert_eq!(different, Vec::<String>::new());
    let plans = golden_plans(PLANS, STORED_AS);
    assert_eq!(plans.len(), 2);
    let different = plan_differences(&ResearchAnswerEvidence, &plans).await;
    assert_eq!(different, Vec::<String>::new());
}

/// A person who left the sources out is not told that the answer has none.
#[tokio::test]
async fn an_empty_list_of_sources_is_not_a_missing_one() {
    for missing in [json!({}), json!({ "citations": null })] {
        assert_eq!(coverage(&read(form(missing)).await), "not supplied");
    }
    for empty in [json!({ "citations": "" }), json!({ "citations": [] })] {
        assert_eq!(coverage(&read(form(empty)).await), "supplied");
    }
    let lines =
        json!({ "citations": " https://salon.example.com/a \r\n\n ftp://salon.example.com/b" });
    assert_eq!(coverage(&read(form(lines)).await), "partial");
}
