// SPDX-License-Identifier: Apache-2.0
//! A page cited beside a competitor is listed once, with a prompt and the passage, until it belongs to somebody tracked.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use super::figures_service::{IN_GERMAN, REVIEW, bench};

#[tokio::test]
async fn a_page_beside_a_competitor_is_worth_asking_until_it_is_a_competitors_own() {
    let (bench, _) = bench().await;
    let server = &bench.0;
    let read = async |query: &str| -> Value {
        let path = format!("/sources/to-ask?days=30{query}");
        let (status, found) = server.send(&server.owner, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        found
    };
    let found = read("&countries=DE").await;
    assert_eq!(found["all"], 1, "{found}");
    let page = &found["pages"][0];
    assert_eq!(page["url"], REVIEW);
    assert_eq!(page["prompt"], IN_GERMAN);
    assert_eq!(page["prompts"], 1);
    assert_eq!(page["competitors"], json!(["Birch Schedule"]));
    let passage = page["passage"].as_str().unwrap_or_default();
    assert!(passage.contains("Birch Studio"), "{page}");

    let rival = server.setup.company;
    let marked = server.mark("reviews.example.com", Some(rival)).await;
    assert_eq!(marked.0, StatusCode::NO_CONTENT);
    assert_eq!(read("").await["pages"], json!([]), "nobody asks a rival");
}
