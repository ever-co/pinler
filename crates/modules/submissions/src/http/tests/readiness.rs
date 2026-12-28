// SPDX-License-Identifier: Apache-2.0
//! The readiness of the product's own site: its home page, read once, and what it links to.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};

use super::{Setup, built, the_profile};

/// The home page of the product, as its site answers it.
fn home(page: &str) -> Recorded {
    let exchanges = json!({ "exchanges": [{
        "name": "home",
        "request": { "url": "https://pg-bridge.example.com/" },
        "answer": { "status": 200, "headers": { "content-type": "text/html" }, "text": page },
    }]});
    Recorded::from_files(&[&exchanges.to_string()]).refuse_unfitted()
}

/// The state of each check, by key, and the address of those that found one.
fn states(report: &Value) -> Vec<(String, String, Value)> {
    let checks = report["checks"].as_array().cloned().unwrap_or_default();
    checks
        .iter()
        .map(|check| {
            let key = check["key"].as_str().unwrap_or_default().to_owned();
            let state = check["state"].as_str().unwrap_or_default().to_owned();
            (key, state, check["url"].clone())
        })
        .collect()
}

#[tokio::test]
async fn the_home_page_of_the_product_says_what_is_ready_before_the_first_submission() {
    let page = r#"<html><head><link rel="icon" href="/favicon.svg"></head><body>
<a href="/docs">Docs</a> <a href="https://pg-bridge.example.com/privacy">Privacy policy</a>
<a href="https://github.com/example-org/pg-bridge/issues">Support</a></body></html>"#;
    let setup = Setup {
        outbound: Some(Arc::new(home(page))),
        ..Setup::default()
    };
    let server = built(setup).await;
    let [acme, _] = two_workspaces();
    let caller = operator_of(&acme);
    let project = server.project(&acme);
    let path = format!("/v1/projects/{}/submissions/readiness", project.uuid());

    let (status, report) = server.send(&caller, Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["site"], "https://pg-bridge.example.com");
    assert_eq!(report["ready"], true, "{report}");
    let site = json!("https://pg-bridge.example.com/");
    let privacy = json!("https://pg-bridge.example.com/privacy");
    let support = json!("https://github.com/example-org/pg-bridge/issues");
    let icon = json!("https://pg-bridge.example.com/favicon.svg");
    let met = |key: &str, url: &Value| (key.to_owned(), "met".to_owned(), url.clone());
    let missing = |key: &str| (key.to_owned(), "missing".to_owned(), Value::Null);
    assert_eq!(
        states(&report),
        [
            met("siteAnswers", &site),
            met("secureAddress", &Value::Null),
            missing("pricingPage"),
            met("privacyPage", &privacy),
            missing("termsPage"),
            met("contactPage", &support),
            met("siteIcon", &icon),
            missing("shareImage"),
        ]
    );

    let profile = format!("/v1/projects/{}/profile", project.uuid());
    let mut paid = the_profile();
    paid["pricing"] = json!("paid");
    let (status, saved) = server
        .send(&caller, Method::PUT, &profile, Some(paid))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let (_, report) = server.send(&caller, Method::GET, &path, None).await;
    assert_eq!(report["ready"], false, "a paid product links to its prices");
    let pricing = &report["checks"][2];
    assert_eq!(pricing["key"], "pricingPage");
    assert_eq!(pricing["needed"], true);
}

#[tokio::test]
async fn a_site_that_does_not_answer_is_not_ready_and_its_pages_are_unknown() {
    let server = built(Setup {
        outbound: Some(Arc::new(Recorded::from_files(&[]).refuse_unfitted())),
        ..Setup::default()
    })
    .await;
    let [acme, _] = two_workspaces();
    let caller = operator_of(&acme);
    let project = server.project(&acme);
    let path = format!("/v1/projects/{}/submissions/readiness", project.uuid());

    let (status, report) = server.send(&caller, Method::GET, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["ready"], false);
    let found: Vec<(String, String)> = states(&report)
        .into_iter()
        .map(|(key, state, _)| (key, state))
        .collect();
    assert_eq!(found[0], ("siteAnswers".to_owned(), "missing".to_owned()));
    assert_eq!(found[3], ("privacyPage".to_owned(), "unknown".to_owned()));
}
