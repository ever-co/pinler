// SPDX-License-Identifier: Apache-2.0
//! The journalists of news articles: each article's own page read for its byline, the authors gathered per outlet, the
//! one with the most articles first, and the articles that named nobody kept apart.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};

use super::{Setup, built};

const FIRST: &str = "https://daily.test/tech/cafes-read-hours";
const SECOND: &str = "https://www.daily.test/tech/menus-online";
const TRADE: &str = "https://trade-news.example.com/2026/hours";
const OFFICE: &str = "https://trade-news.example.com/2026/office";
const GONE: &str = "https://gone.example.com/hours";

/// The articles as their sites answer them.
fn articles() -> Recorded {
    let dana = |headline: &str, day: &str| {
        format!(
            r#"<script type="application/ld+json">{{"@type":"NewsArticle","headline":"{headline}","datePublished":"{day}",
            "author":{{"@type":"Person","name":"Dana Ortiz","url":"/authors/dana-ortiz"}}}}</script>"#
        )
    };
    let trade = r#"<title>Opening hours go online</title><meta name="author" content="Lee Park">
        <meta property="article:author" content="https://trade-news.example.com/people/lee-park">"#;
    let office = r#"<title>Office news</title><meta name="author" content="https://trade-news.example.com/">"#;
    let page = |name: &str, url: &str, status: u16, text: &str| {
        json!({
            "name": name,
            "request": { "url": url },
            "answer": { "status": status, "headers": { "content-type": "text/html" }, "text": text },
        })
    };
    let exchanges = json!({ "exchanges": [
        page("first", FIRST, 200, &dana("Cafes read their hours", "2026-12-14")),
        page("second", SECOND, 200, &dana("Menus go online", "2026-12-11")),
        page("trade", TRADE, 200, trade),
        page("office", OFFICE, 200, office),
        page("gone", GONE, 404, ""),
    ]});
    Recorded::from_files(&[&exchanges.to_string()]).refuse_unfitted()
}

/// Each journalist as `name:site:articles`.
fn named(view: &Value) -> Vec<String> {
    let all = view["journalists"].as_array().cloned().unwrap_or_default();
    let each = all.iter().map(|journalist| {
        let name = journalist["name"].as_str().unwrap_or_default();
        let site = journalist["site"].as_str().unwrap_or_default();
        let count = journalist["articles"].as_array().map_or(0, Vec::len);
        format!("{name}:{site}:{count}")
    });
    each.collect()
}

#[tokio::test]
async fn the_journalists_of_news_articles_are_read_from_the_articles_own_pages() {
    let [acme, birch] = two_workspaces();
    let server = built(Setup {
        outbound: Some(Arc::new(articles())),
        ..Setup::default()
    })
    .await;
    let project = server.project(&acme);
    let path = format!("/v1/projects/{}/journalists", project.uuid());
    let caller = operator_of(&acme);
    let urls = json!({ "urls": [FIRST, TRADE, SECOND, OFFICE, GONE, FIRST] });
    let (status, found) = server
        .send(&caller, Method::POST, &path, Some(urls.clone()))
        .await;
    assert_eq!(status, StatusCode::OK, "{found}");
    assert_eq!(
        named(&found),
        [
            "Dana Ortiz:daily.test:2",
            "Lee Park:trade-news.example.com:1"
        ],
        "the one with the most articles first, each article once: {found}"
    );
    let dana = &found["journalists"][0];
    assert_eq!(dana["authorUrl"], "https://daily.test/authors/dana-ortiz");
    assert_eq!(dana["articles"][0]["url"], FIRST);
    assert_eq!(dana["articles"][0]["headline"], "Cafes read their hours");
    assert_eq!(dana["articles"][0]["publishedAt"], "2026-12-14");
    let lee = &found["journalists"][1];
    assert_eq!(
        lee["authorUrl"],
        "https://trade-news.example.com/people/lee-park"
    );
    assert_eq!(lee["articles"][0]["headline"], "Opening hours go online");
    let unread = json!([
        { "url": OFFICE, "reason": "no-author" },
        { "url": GONE, "reason": "gone" },
    ]);
    assert_eq!(found["unread"], unread);

    let plain = json!({ "urls": ["http://daily.test/tech"] });
    let (status, _) = server.send(&caller, Method::POST, &path, Some(plain)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "https only");
    let many: Vec<String> = (0..21)
        .map(|at| format!("https://daily.test/{at}"))
        .collect();
    let (status, _) = server
        .send(&caller, Method::POST, &path, Some(json!({ "urls": many })))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "20 articles at most");
    let (status, _) = server
        .send(&operator_of(&birch), Method::POST, &path, Some(urls))
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another workspace reads nothing"
    );
}
