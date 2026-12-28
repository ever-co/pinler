// SPDX-License-Identifier: Apache-2.0
//! The supplier keeps the rules of a research provider.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Failure;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_research_dataforseo::DataForSeo;
use ever_pinler_research_provider_api::ResearchProvider;
use ever_pinler_research_provider_api::testing::conformance::{self, Bench, Case, Ran};
use serde_json::json;

use crate::operations::{planned, right_inputs};
use crate::support::{answering, host, provider};

/// The supplier while it can finish no task.
struct WithoutAnswers;

#[async_trait]
impl Bench for WithoutAnswers {
    fn provider(&self) -> Arc<dyn ResearchProvider> {
        let task = json!({ "id": "task-1", "status_code": 40501 });
        let answer = json!({ "status_code": 20000, "tasks": [task] });
        let supplier = answering(&json!({ "status": 200, "json": answer }));
        provider(host(&supplier).build())
    }

    fn manifest(&self) -> Manifest {
        DataForSeo.manifest()
    }

    fn cases(&self) -> Vec<Case> {
        let right = right_inputs().map(|(operation, input)| {
            Case::new(operation, operation, input)
                .plans(planned(operation))
                .runs(Ran::Fails(Failure::Permanent))
        });
        let empty = Case::new("no keyword", "keywords", json!({ "keyword": " " }));
        let address = json!({ "target": "https://example.com/a" });
        let address = Case::new("an address in place of a site", "links", address);
        let label = "Target domain (defaults to this project)";
        let wrong = [
            empty.refuses("Seed keyword must be filled in."),
            address.refuses(&format!(
                "{label}: enter a domain name such as example.com."
            )),
        ];
        right.into_iter().chain(wrong).collect()
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_research_provider() {
    conformance::provider(&WithoutAnswers).await;
}
