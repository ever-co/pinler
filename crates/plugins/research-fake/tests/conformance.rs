// SPDX-License-Identifier: Apache-2.0
//! Every built-in fake keeps the rules of a research provider.
#![expect(
    clippy::expect_used,
    reason = "the helpers of a test stop it where it fails"
)]

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Failure;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Plugin;
use ever_pinler_plugin_research_fake::ResearchFake;
use ever_pinler_research_provider_api::testing::conformance::{self, Bench, Case, Ran};
use ever_pinler_research_provider_api::{Plan, ResearchProvider, RunResult};
use serde_json::json;

fn result(value: serde_json::Value) -> Ran {
    Ran::Result(serde_json::from_value::<RunResult>(value).expect("a result"))
}

fn cases(id: &str) -> Vec<Case> {
    match id {
        "metered-sample" => vec![
            Case::new(
                "two samples",
                "measure",
                json!({ "samples": 2, "term": "salons" }),
            )
            .plans(Plan::per_call(2))
            .runs(result(json!({
                "observations": [{ "kind": "local-measurement", "label": "salons", "value": 2 }],
                "recommendations": []
            }))),
            Case::new(
                "nine samples",
                "measure",
                json!({ "samples": 9, "term": "salons" }),
            )
            .refuses("Enter one to five samples."),
            Case::new("no term", "measure", json!({ "samples": 2, "term": " " }))
                .refuses("Research term must be filled in."),
        ],
        "rank-archive-fixture" => vec![
            Case::new("a rank", "rank", json!({ "keyword": "numeric rank" })).runs(result(json!({
                "observations": [
                    { "kind": "source", "label": "Source", "value": "Recorded sample" },
                    { "kind": "rank", "label": "numeric rank", "value": 5,
                      "details": { "state": "found", "returned": 6 } }
                ],
                "recommendations": []
            }))),
            Case::new("no capture", "rank", json!({ "keyword": "salons" }))
                .runs(Ran::Fails(Failure::Permanent)),
            Case::new("no keyword", "rank", json!({})).refuses("Keyword must be filled in."),
            Case::new("keywords", "keywords", json!({})),
        ],
        "news-sample" => vec![Case::new("news", "news", json!({ "query": "salons" }))],
        "video-sample" => vec![
            Case::new(
                "a video",
                "transcript",
                json!({ "video": "https://youtu.be/xyz789" }),
            ),
            Case::new("no video", "transcript", json!({ "video": "salons" }))
                .runs(Ran::Fails(Failure::Permanent)),
        ],
        _ => vec![
            Case::new("a sample", "sample", json!({})).runs(result(json!({
                "observations": [],
                "recommendations": []
            }))),
        ],
    }
}

struct FakeBench(ResearchFake);

#[async_trait]
impl Bench for FakeBench {
    fn provider(&self) -> Arc<dyn ResearchProvider> {
        self.0.provider()
    }

    fn manifest(&self) -> Manifest {
        self.0.manifest()
    }

    fn cases(&self) -> Vec<Case> {
        cases(&self.0.fixture().id)
    }
}

#[tokio::test]
async fn every_built_in_fake_keeps_the_rules_of_a_provider() {
    for fake in ResearchFake::all().expect("the files of this crate") {
        conformance::provider(&FakeBench(fake)).await;
    }
}
