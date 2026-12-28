// SPDX-License-Identifier: Apache-2.0
//! The made-up rules keep the rules of both contracts.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::Arc;

use ever_pinler_page_rule_api::testing::conformance as page_kit;
use ever_pinler_page_rule_api::{PageMethod, PageRules};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_rule_fake::RuleFake;
use ever_pinler_recommendation_rule_api::RecommendationRules;
use ever_pinler_recommendation_rule_api::testing::conformance as result_kit;
use ever_pinler_research_provider_api::{Recommendation, RunResult};
use serde_json::{Value, json};

struct Bench(RuleFake);

fn bench() -> Bench {
    Bench(RuleFake::built_in().expect("the file of the crate"))
}

fn result(value: Value) -> RunResult {
    serde_json::from_value(value).expect("a result")
}

fn promise(method: &str) -> Value {
    json!({
        "kind": "made-up-finding", "label": "Promise on the page", "value": 2, "url": "https://salon.example.com/",
        "details": { "rule": "made-up-promise", "method": method },
    })
}

impl page_kit::Bench for Bench {
    fn rules(&self) -> Arc<dyn PageRules> {
        Arc::new(self.0.clone())
    }

    fn manifest(&self) -> Manifest {
        self.0.manifest()
    }

    fn cases(&self) -> Vec<page_kit::Case> {
        let html = "<p>We guarantee it. A guarantee.</p><a href=\"tel:123\">Call</a>";
        let advice = json!([{
            "priority": "low", "title": "Check the promise", "evidence": [0],
            "reason": "The page promises something. Check that it holds.",
        }]);
        let telephone = json!({
            "kind": "made-up-finding", "label": "Telephone link", "value": 1, "url": "https://salon.example.com/",
            "details": { "rule": "made-up-telephone", "method": "http" },
        });
        vec![
            page_kit::Case {
                name: "a pasted page, without the rule to choose".to_owned(),
                page: page_kit::sample_page(html, PageMethod::Snapshot),
                chosen: None,
                finds: result(
                    json!({ "observations": [promise("snapshot")], "recommendations": advice }),
                ),
            },
            page_kit::Case {
                name: "a fetched page, with the rule to choose".to_owned(),
                page: page_kit::sample_page(html, PageMethod::Http),
                chosen: Some("made-up-telephone".to_owned()),
                finds: result(
                    json!({ "observations": [promise("http"), telephone], "recommendations": advice }),
                ),
            },
            page_kit::Case {
                name: "a page without the words".to_owned(),
                page: page_kit::sample_page("<p>Hello</p>", PageMethod::Http),
                chosen: None,
                finds: RunResult::default(),
            },
        ]
    }
}

impl result_kit::Bench for Bench {
    fn rule(&self) -> Arc<dyn RecommendationRules> {
        Arc::new(self.0.clone())
    }

    fn cases(&self) -> Vec<result_kit::Case> {
        let found = json!({
            "observations": [
                { "kind": "made-up-page", "label": "A page", "value": null },
                { "kind": "made-up-rank", "label": "A rank", "value": 4 },
            ],
            "recommendations": [],
        });
        let added: Vec<Recommendation> = serde_json::from_value(json!([{
            "priority": "medium", "title": "Look at the made-up rank", "evidence": [1],
            "reason": "The run measured a made-up rank.",
        }]))
        .expect("a recommendation");
        vec![result_kit::Case {
            name: "one of its kind".to_owned(),
            result: result(found),
            adds: added,
        }]
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_plugin_of_page_rules() {
    page_kit::rules(&bench()).await;
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_recommendation_rule() {
    result_kit::rule(&bench()).await;
}
