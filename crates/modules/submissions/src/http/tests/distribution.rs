// SPDX-License-Identifier: Apache-2.0
//! Where a press release goes and where it went live: the news services of the catalog with their rules and prices,
//! and the pages the person found the release on, read for the release and its link, ranked by their sites.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_core::id::IdGenerator as _;
use ever_pinler_core::principal::Workspace;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_research_data_api::testing::FakeResearchData;
use ever_pinler_test_utils::{CountedIds, two_workspaces};
use serde_json::{Value, json};
use uuid::Uuid;

use super::press::Press;
use super::{Setup, built};
use crate::catalogue::DESTINATION_FILES;

const WIRE: &str = "https://news-wire.example.com/releases/pg-bridge-2";
const DAILY: &str = "https://daily.test/tech/pg-bridge-2";
const OTHER: &str = "https://other-news.example.com/today";
const GONE: &str = "https://gone.example.com/pg-bridge";

/// A made-up news service, read as the catalog would hand it over.
fn outlets() -> String {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/press");
    format!("{folder}/news-wire.json")
}

/// The pages as their sites answer them: two carry the release, one does not name it, one is gone.
fn pages() -> Recorded {
    let wire = r#"<h1>Pg Bridge 2.0 reads replicas</h1><a href="https://pg-bridge.example.com/" rel="nofollow">site</a>"#;
    let daily = "<p>Pg Bridge 2.0 reads replicas, its makers said.</p>";
    let page = |name: &str, url: &str, status: u16, text: &str| {
        json!({
            "name": name,
            "request": { "url": url },
            "answer": { "status": status, "headers": { "content-type": "text/html" }, "text": text },
        })
    };
    let exchanges = json!({ "exchanges": [
        page("wire", WIRE, 200, wire),
        page("daily", DAILY, 200, daily),
        page("other", OTHER, 200, "<p>Nothing about it here.</p>"),
        page("gone", GONE, 404, ""),
    ]});
    Recorded::from_files(&[&exchanges.to_string()]).refuse_unfitted()
}

/// The research of the installation: the daily site has more referring domains than the wire.
fn research(workspace: &Workspace) -> Arc<FakeResearchData> {
    let project = CountedIds::default().next();
    let run = Uuid::from_u128(9);
    let cited = |url: &str, citations: u64, engine: &str, question: &str| {
        json!({
            "page_id": "0".repeat(64),
            "url": url,
            "site": "daily.test",
            "citations": citations,
            "question_count": 1,
            "questions": [question],
            "engines": [engine],
            "owner": "other",
            "first_cited_at": "2026-12-10T09:00:00Z",
            "last_cited_at": "2026-12-14T09:00:00Z",
            "run": run,
            "observation": 0,
        })
    };
    let marked = format!("{DAILY}?utm_source=chat.example");
    let fixture = json!({
        "now": "2026-12-15T09:00:00Z",
        "projects": [{ "id": project, "workspace": workspace.id, "domain": "pg-bridge.example.com" }],
        "runs": [],
        "cited_pages": {
            project.to_string(): [
                cited(DAILY, 3, "perplexity", "Which tools query PostgreSQL?"),
                cited(&marked, 2, "chatgpt", "How do agents read a database?"),
                cited("https://daily.test/tech/another-story", 9, "gemini", "What is new?"),
            ],
        },
        "site_readings": {
            project.to_string(): [
                { "site": "daily.test", "referring_domains": { "value": 900, "read_at": "2026-12-12", "run": run } },
                { "site": "news-wire.example.com", "referring_domains": { "value": 120, "read_at": "2026-12-12", "run": run } },
            ],
        },
    });
    let fake = FakeResearchData::from_file(&fixture.to_string());
    Arc::new(fake.unwrap_or_else(|error| panic!("{error}")))
}

/// Each page as `site:state:link`, the link as its rel words or none.
fn pickups(view: &Value) -> Vec<String> {
    let all = view["pickups"].as_array().cloned().unwrap_or_default();
    let each = all.iter().map(|pickup| {
        let site = pickup["site"].as_str().unwrap_or_default();
        let state = pickup["state"].as_str().unwrap_or_default();
        let link = match pickup["linkHref"].as_str() {
            Some(_) => pickup["linkRel"].to_string(),
            None => "none".to_owned(),
        };
        format!("{site}:{state}:{link}")
    });
    each.collect()
}

#[tokio::test]
async fn an_approved_release_is_handed_to_the_news_services_and_its_pages_are_read() {
    let [acme, birch] = two_workspaces();
    let server = built(Setup {
        settings: vec![(DESTINATION_FILES, outlets())],
        outbound: Some(Arc::new(pages())),
        research_data: Some(research(&acme)),
        ..Setup::default()
    })
    .await;
    let press = Press {
        server: &server,
        workspace: &acme,
        project: server.project(&acme),
    };
    press.profiled().await;
    let release = press.approved().await;
    let id = release["id"].as_str().unwrap_or_default().to_owned();

    let empty = press
        .ok(Method::GET, &format!("/{id}/distribution"), None)
        .await;
    let outlet = &empty["outlets"][0];
    assert_eq!(outlet["destinationId"], "directory:news-wire");
    assert_eq!(outlet["url"], "https://news-wire.example.com/send");
    assert_eq!(outlet["cost"], "paid");
    let plan = json!({ "name": "One release", "price": 99.0, "currency": "USD", "period": "once", "from": false, "linkKind": null });
    assert_eq!(outlet["plans"], json!([plan]));
    assert_eq!(outlet["checklist"][0], "One release a day.");
    assert_eq!(empty["pickups"], json!([]));

    for url in [WIRE, DAILY, OTHER, GONE] {
        press
            .ok(
                Method::POST,
                &format!("/{id}/pickups"),
                Some(json!({ "url": url })),
            )
            .await;
    }
    let read = press
        .ok(Method::GET, &format!("/{id}/distribution"), None)
        .await;
    let ranked = [
        "daily.test:live:none",
        "news-wire.example.com:live:[\"nofollow\"]",
        "gone.example.com:gone:none",
        "other-news.example.com:missing:none",
    ];
    assert_eq!(
        pickups(&read),
        ranked,
        "the site with the most referring domains first: {read}"
    );
    assert_eq!(read["pickups"][0]["referringDomains"]["value"], 900);
    let cited = json!({
        "times": 5,
        "engines": ["chatgpt", "perplexity"],
        "questions": ["Which tools query PostgreSQL?", "How do agents read a database?"],
    });
    assert_eq!(read["pickups"][0]["citations"], cited);
    let never = json!({ "times": 0, "engines": [], "questions": [] });
    assert_eq!(read["pickups"][1]["citations"], never);
    let (status, twice) = press
        .call(
            Method::POST,
            &format!("/{id}/pickups"),
            Some(json!({ "url": WIRE })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "one page once: {twice}");
    let checked = press
        .ok(Method::POST, &format!("/{id}/pickups/check"), None)
        .await;
    assert_eq!(pickups(&checked), ranked);

    let gone = read["pickups"][2]["id"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let removed = press
        .ok(Method::DELETE, &format!("/{id}/pickups/{gone}"), None)
        .await;
    assert_eq!(pickups(&removed).len(), 3);
    let (status, _) = press
        .call(Method::DELETE, &format!("/{id}/pickups/{gone}"), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let elsewhere = Press {
        server: &server,
        workspace: &birch,
        project: press.project,
    };
    let (status, _) = elsewhere
        .call(Method::GET, &format!("/{id}/distribution"), None)
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another workspace reads nothing"
    );
}
