// SPDX-License-Identifier: Apache-2.0
//! A supplier of this build, from the key a workspace saves on the providers page to the end of a run. The supplier is
//! played from recorded answers, and the key is made up.
#![cfg(all(feature = "connections", feature = "research-serpapi"))]

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_api::compose;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};
use time::Duration;

use crate::research::Project;
use crate::server::Server;

const SEARCHES: &str = include_str!("../../../plugins/research-serpapi/tests/searches.json");
/// What seals the keys the workspaces save.
const SEAL: (&str, &str) = (
    "PINLER_CREDENTIALS_SECRET",
    "6d6164652d75702d6b65792d6f662d7468652d6f70657261746f722d3132330a",
);
const MADE_UP_KEY: &str = "made-up-key";

fn rank(keyword: &str) -> Value {
    json!({ "providerId": "serpapi", "capability": "rank", "input": { "keyword": keyword } })
}

/// The key of every request the supplier got.
fn keys_sent(supplier: &Recorded) -> Vec<String> {
    let asked = supplier.asked();
    let parameters = asked.iter().flat_map(|request| request.url.query_pairs());
    let keys = parameters.filter(|(name, _)| name == "api_key");
    keys.map(|(_, key)| key.into_owned()).collect()
}

#[tokio::test]
async fn a_workspace_connects_a_supplier_and_its_run_ends() {
    let supplier = Arc::new(Recorded::from_files(&[SEARCHES]));
    let server = Server::reaching(supplier.clone(), &compose(), &[SEAL]).await;
    let [acme, _] = two_workspaces();
    let owner = operator_of(&acme);
    let project = Project::of(&server, owner.clone()).await;

    let (status, refused) = project.post("runs", rank("salon booking")).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{refused}");
    assert_eq!(refused["code"], "provider_not_configured");

    let settings = (Method::PATCH, "/v1/providers/serpapi/settings");
    let keys = json!({ "credentials": { "apiKey": MADE_UP_KEY } });
    let (status, saved) = server.ask(&owner, settings, Some(keys)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (status, listed) = server
        .ask(&owner, (Method::GET, "/v1/providers"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let mut listed = listed.as_array().expect("a list").iter();
    let listed = listed.find(|provider| provider["id"] == "serpapi");
    assert_eq!(listed.expect("the supplier")["configured"], true);
    assert_eq!(supplier.asked().len(), 0, "a saved key asks nobody");

    let (status, run) = project.post("runs", rank("salon booking")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{run}");
    server.work_after(Duration::ZERO).await;
    let (status, run) = project.post("runs", rank("no account")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{run}");
    server.work_after(Duration::MINUTE).await;

    let runs = project.whole_runs().await;
    let [failed, completed] = runs.as_slice() else {
        panic!("two runs: {runs:?}");
    };
    assert_eq!(completed["status"], "completed", "{completed}");
    let place = &completed["observations"][0];
    assert_eq!(
        (&place["kind"], &place["value"]),
        (&json!("rank"), &json!(2))
    );
    assert_eq!(failed["status"], "failed", "{failed}");
    let shown = json!([saved, runs]).to_string();
    assert!(!shown.contains(MADE_UP_KEY), "the key is in no answer");

    let keys = keys_sent(&supplier);
    assert_eq!(keys, [MADE_UP_KEY; 2], "each run sends one search");
}

/// The operator of the old server set this variable, and it still pays for the workspaces that have no key.
#[tokio::test]
async fn the_key_of_the_operator_pays_for_a_run() {
    let supplier = Arc::new(Recorded::from_files(&[SEARCHES]));
    let variables = [("SERPAPI_KEY", MADE_UP_KEY)];
    let server = Server::reaching(supplier.clone(), &compose(), &variables).await;
    let [acme, _] = two_workspaces();
    let project = Project::of(&server, operator_of(&acme)).await;
    let (status, run) = project.post("runs", rank("salon booking")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{run}");
    server.work_after(Duration::ZERO).await;
    assert_eq!(project.whole_runs().await[0]["status"], "completed");
    assert_eq!(keys_sent(&supplier), [MADE_UP_KEY]);
}

/// A key opens the supplier it belongs to and no other.
#[cfg(feature = "research-searchapi")]
#[tokio::test]
async fn each_supplier_has_a_key_of_its_own() {
    let supplier = Arc::new(Recorded::from_files(&[SEARCHES]));
    let variables = [("SEARCHAPI_API_KEY", MADE_UP_KEY)];
    let server = Server::reaching(supplier, &compose(), &variables).await;
    let [acme, _] = two_workspaces();
    let list = (Method::GET, "/v1/providers");
    let (status, listed) = server.ask(&operator_of(&acme), list, None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let listed = listed.as_array().expect("a list");
    let configured = |id: &str| {
        let found = listed.iter().find(|provider| provider["id"] == id);
        found.expect("a supplier of this build")["configured"].clone()
    };
    assert_eq!(configured("searchapi"), true);
    assert_eq!(configured("serpapi"), false);
}
