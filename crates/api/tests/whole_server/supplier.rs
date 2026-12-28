// SPDX-License-Identifier: Apache-2.0
//! Research with a real supplier on a whole server: a workspace connects its own account on the page of its providers,
//! and a run asks, and pays, with that one alone.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_api::compose;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};
use time::Duration;

use crate::server::Server;

/// What the supplier answered the old app.
const SUPPLIER: &str =
    include_str!("../../../../tests/standin/suppliers/dataforseo/commercial-fetch.recorded.json");
const SETTINGS: &str = "/v1/providers/dataforseo/settings";
/// The key of the installation, which seals the accounts people save.
const SEALING: (&str, &str) = (
    "PINLER_CREDENTIALS_SECRET",
    "1111111111111111111111111111111111111111111111111111111111111111",
);
/// `workspace:made-up`.
const ACCOUNT_OF_THE_WORKSPACE: &str = "Basic d29ya3NwYWNlOm1hZGUtdXA=";

#[tokio::test]
async fn a_workspace_connects_its_account_and_a_run_pays_with_it() {
    let supplier = Arc::new(Recorded::from_files(&[SUPPLIER]));
    let server = Server::reaching(Arc::clone(&supplier) as _, &compose(), &[SEALING]).await;
    let [acme, _] = two_workspaces();
    let owner = operator_of(&acme);
    let ask = async |method: Method, path: &str, body: Option<Value>| {
        server.ask(&owner, (method, path), body).await
    };

    let product = json!({ "name": "Slotwise", "domain": "example.org", "market": "US" });
    let (status, project) = ask(Method::POST, "/v1/projects", Some(product)).await;
    assert_eq!(status, StatusCode::CREATED, "{project}");
    let project = project["id"].as_str().expect("an id");
    let runs = format!("/v1/projects/{project}/runs");
    let research = json!({
        "providerId": "dataforseo",
        "capability": "keywords",
        "input": { "keyword": "packing cases", "locationCode": 2724 },
    });
    let (status, refused) = ask(Method::POST, &runs, Some(research.clone())).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{refused}");
    assert_eq!(refused["code"], "provider_not_configured");

    let account = json!({ "credentials": { "login": "workspace", "password": "made-up" } });
    let (status, saved) = ask(Method::PATCH, SETTINGS, Some(account)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["configured"], true);
    assert_eq!(saved["values"], json!({ "login": "workspace" }));

    let wrong = json!({ "keyword": "packing cases", "locationCode": 0 });
    let wrong = json!({ "providerId": "dataforseo", "capability": "keywords", "input": wrong });
    let (status, refused) = ask(Method::POST, &runs, Some(wrong)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(supplier.asked().len(), 0, "nothing was paid for so far");

    let (status, run) = ask(Method::POST, &runs, Some(research)).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{run}");
    server.work_after(Duration::ZERO).await;
    let (_, done) = ask(Method::GET, &runs, None).await;
    let done = done.as_array().expect("a list");
    assert_eq!(done.len(), 1, "a refused input leaves no run");
    let found = &done[0]["observations"][0];
    assert_eq!(
        json!([
            done[0]["status"],
            found["label"],
            found["details"]["difficulty"]
        ]),
        json!(["completed", "reusable packing case", 47])
    );
    let [request] = &supplier.asked()[..] else {
        panic!("one paid question for a run");
    };
    let sent = (
        "authorization".to_owned(),
        ACCOUNT_OF_THE_WORKSPACE.to_owned(),
    );
    assert!(request.headers.contains(&sent));
}

/// The sign-in lasts, so the run asks for a token first. A property of another site is saved and is not enough.
#[tokio::test]
async fn a_workspace_reads_its_own_clicks_at_google() {
    let token = json!({ "access_token": "made-up-token" });
    let clicks =
        json!({ "keys": ["packing cases", "https://www.example.org/cases"], "clicks": 12 });
    let property = "sc-domain%3Aexample.org";
    let google = json!({ "exchanges": [
        {
            "name": "a token",
            "request": { "method": "POST", "url": "https://oauth2.googleapis.com/token" },
            "answer": { "status": 200, "json": token },
        },
        {
            "name": "the clicks",
            "request": {
                "method": "POST",
                "url": format!("https://www.googleapis.com/webmasters/v3/sites/{property}/searchAnalytics/query"),
                "headers": { "authorization": "Bearer made-up-token" },
            },
            "answer": { "status": 200, "json": { "rows": [clicks] } },
        },
    ] });
    let google = Arc::new(Recorded::from_files(&[&google.to_string()]));
    let server = Server::reaching(Arc::clone(&google) as _, &compose(), &[SEALING]).await;
    let [acme, _] = two_workspaces();
    let owner = operator_of(&acme);
    let ask = async |method: Method, path: &str, body: Option<Value>| {
        server.ask(&owner, (method, path), body).await
    };

    let product = json!({ "name": "Slotwise", "domain": "example.org", "market": "US" });
    let (_, project) = ask(Method::POST, "/v1/projects", Some(product)).await;
    let runs = format!(
        "/v1/projects/{}/runs",
        project["id"].as_str().expect("an id")
    );
    let research = json!({
        "providerId": "search-console",
        "capability": "performance",
        "input": { "startDate": "2026-01-01", "endDate": "2026-01-07" },
    });
    let account = |property: &str| {
        json!({ "credentials": {
            "domain": "example.org",
            "siteUrl": property,
            "clientId": "made-up-client",
            "clientSecret": "made-up-secret",
            "refreshToken": "made-up-refresh",
        } })
    };
    let settings = "/v1/providers/search-console/settings";
    let of_another = account("sc-domain:other.example");
    let (status, saved) = ask(Method::PATCH, settings, Some(of_another)).await;
    assert_eq!(
        (status, &saved["configured"]),
        (StatusCode::OK, &json!(false))
    );
    let (status, refused) = ask(Method::POST, &runs, Some(research.clone())).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{refused}");

    let own = account("sc-domain:example.org");
    let (status, saved) = ask(Method::PATCH, settings, Some(own)).await;
    assert_eq!(
        (status, &saved["configured"]),
        (StatusCode::OK, &json!(true))
    );
    let shown = saved.to_string();
    assert!(!shown.contains("made-up-secret") && !shown.contains("made-up-refresh"));
    assert_eq!(google.asked().len(), 0);

    let (status, run) = ask(Method::POST, &runs, Some(research)).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{run}");
    server.work_after(Duration::ZERO).await;
    let (_, done) = ask(Method::GET, &runs, None).await;
    let found = &done[0]["observations"][0];
    assert_eq!(
        json!([done[0]["status"], found["label"], found["value"]]),
        json!(["completed", "packing cases", 12]),
        "{done}"
    );
    assert_eq!(google.asked().len(), 2);
}

/// A person who signed in at Google has named no property yet. That is enough for the properties of the account and for
/// a project that takes one of them, and not for a run of research.
#[tokio::test]
async fn a_sign_in_at_google_is_enough_to_connect_the_days_of_a_site() {
    let sites = json!([
        { "siteUrl": "sc-domain:example.org", "permissionLevel": "siteOwner" },
        { "siteUrl": "https://other.example/", "permissionLevel": "siteFullUser" },
    ]);
    let google = json!({ "exchanges": [
        {
            "name": "a token",
            "request": { "method": "POST", "url": "https://oauth2.googleapis.com/token" },
            "answer": { "status": 200, "json": { "access_token": "made-up-token" } },
        },
        {
            "name": "the sites",
            "request": { "url": "https://www.googleapis.com/webmasters/v3/sites" },
            "answer": { "status": 200, "json": { "siteEntry": sites } },
        },
    ] });
    let google = Arc::new(Recorded::from_files(&[&google.to_string()]));
    let server = Server::reaching(Arc::clone(&google) as _, &compose(), &[SEALING]).await;
    let [acme, _] = two_workspaces();
    let owner = operator_of(&acme);
    let ask = async |method: Method, path: &str, body: Option<Value>| {
        server.ask(&owner, (method, path), body).await
    };
    let product = json!({ "name": "Slotwise", "domain": "example.org", "market": "US" });
    let (_, project) = ask(Method::POST, "/v1/projects", Some(product)).await;
    let project = project["id"].as_str().expect("an id");
    let site_data = format!("/v1/projects/{project}/site-data");
    let properties = format!("{site_data}/sources/ever.research.search-console/properties");
    let (status, refused) = ask(Method::GET, &properties, None).await;
    let code = refused["code"].as_str();
    assert_eq!((status, code), (StatusCode::CONFLICT, Some("no_account")));

    let sign_in = json!({ "credentials": {
        "clientId": "made-up-client",
        "clientSecret": "made-up-secret",
        "refreshToken": "made-up-refresh",
    } });
    let settings = "/v1/providers/search-console/settings";
    let (status, saved) = ask(Method::PATCH, settings, Some(sign_in)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["configured"], false, "it names no property for a run");

    let (status, listed) = ask(Method::GET, &properties, None).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let listed = listed["properties"].as_array().expect("a list");
    let covered: Vec<_> = listed
        .iter()
        .map(|one| (one["id"].as_str(), one["coversProject"].as_bool()))
        .collect();
    assert_eq!(
        covered,
        [
            (Some("sc-domain:example.org"), Some(true)),
            (Some("https://other.example/"), Some(false)),
        ]
    );
    let connection = format!("{site_data}/connections/ever.research.search-console");
    let property = json!({ "property": "sc-domain:example.org" });
    let (status, connected) = ask(Method::PUT, &connection, Some(property)).await;
    assert_eq!(status, StatusCode::OK, "{connected}");
    assert_eq!(connected["gives"], json!(["search", "index"]));
    assert_eq!(connected["state"], "first_import");
}
