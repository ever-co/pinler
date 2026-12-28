// SPDX-License-Identifier: Apache-2.0
//! The supplier under the id, the name and the account the old list gave it.

use std::sync::Arc;

use ever_pinler_plugin_api::plugin::Plugin as _;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_research_dataforseo::DataForSeo;
use ever_pinler_research_provider_api::RunRequest;
use ever_pinler_research_provider_api::old_shape::old_provider;
use ever_pinler_research_provider_api::testing::conformance::sample_project;
use ever_pinler_supplier_evidence::testing::old_listing;
use serde_json::Map;

use crate::support;

const OLD: &str = include_str!("../../../../../tests/golden/extensions/registries.json");

#[test]
fn it_is_listed_as_the_old_app_listed_it() {
    let old = old_listing(OLD, "dataforseo");
    let new = old_provider(&DataForSeo.manifest(), false, &|_| Vec::new());
    for member in [
        "id",
        "name",
        "credentialFields",
        "operations",
        "capabilities",
    ] {
        assert_eq!(new[member], old[member], "{member}");
    }
    let operations = new["operations"].as_object();
    assert_eq!(operations.map_or(0, Map::len), 11);
}

#[tokio::test]
async fn a_kind_of_research_it_does_not_have_is_refused_without_a_call() {
    let supplier = Arc::new(Recorded::default());
    let provider = support::provider(support::host(&supplier).build());
    let request = RunRequest {
        operation: "horoscope".to_owned(),
        input: Map::new(),
        project: sample_project(),
    };
    let planned = provider.plan(&support::call(), request.clone()).await;
    let planned = planned.expect_err("no such offer");
    assert_eq!(
        planned.person.as_deref(),
        Some("Unknown research operation.")
    );
    let ran = provider.run(&support::call(), request).await;
    let ran = ran.expect_err("no such offer");
    assert_eq!(ran.log, "Unsupported research operation.");
    assert_eq!(supplier.asked().len(), 0);
}
