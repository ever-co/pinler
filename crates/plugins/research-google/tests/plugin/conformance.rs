// SPDX-License-Identifier: Apache-2.0
//! Both suppliers keep the rules of a research provider.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Failure;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_research_google::Google;
use ever_pinler_research_provider_api::ResearchProvider;
use ever_pinler_research_provider_api::testing::conformance::{self, Bench, Case, Ran};
use serde_json::json;

use crate::support::{account, answers, operation, provider, week};

/// A supplier whose sign-in was taken back.
struct TakenBack(Google);

#[async_trait]
impl Bench for TakenBack {
    fn provider(&self) -> Arc<dyn ResearchProvider> {
        let refused = json!({ "status": 400, "json": { "error": "invalid_grant" } });
        let supplier = answers(&vec![refused; 8]);
        let mut account = account(self.0);
        account.insert("domain".to_owned(), "salon.example.com".to_owned());
        provider(self.0, &account, &supplier)
    }

    fn manifest(&self) -> Manifest {
        self.0.manifest()
    }

    fn cases(&self) -> Vec<Case> {
        let case = |name: &str, input| Case::new(name, operation(self.0), input);
        let reversed = json!({ "startDate": "2026-01-02", "endDate": "2026-01-01" });
        let no_day = json!({ "startDate": "2026-02-30", "endDate": "soon" });
        vec![
            case("a week", week()).runs(Ran::Fails(Failure::Halt)),
            case("a period that ends before it starts", reversed)
                .refuses("The end date must follow the start date."),
            case("no days", no_day).refuses(
                "Start date (YYYY-MM-DD): enter a date as YYYY-MM-DD. \
                 End date (YYYY-MM-DD): enter a date as YYYY-MM-DD.",
            ),
            case("no end", json!({ "startDate": "2026-01-02" }))
                .refuses("End date (YYYY-MM-DD) must be filled in."),
        ]
    }
}

#[tokio::test]
async fn both_keep_the_rules_of_a_research_provider() {
    for google in Google::ALL {
        conformance::provider(&TakenBack(google)).await;
    }
}
