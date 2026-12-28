// SPDX-License-Identifier: Apache-2.0
//! The rough volume of a prompt from the newest keyword research, on made-up runs of a research fake.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use uuid::Uuid;

use super::Server;

const OLDER: &str = "01955000-0000-7000-8000-00000000e101";
const NEWEST: &str = "01955000-0000-7000-8000-00000000e102";
const FAILED: &str = "01955000-0000-7000-8000-00000000e103";

fn keyword(label: &str, searches: u64) -> Value {
    json!({ "kind": "keyword", "label": label, "value": searches })
}

fn run(id: &str, project: Uuid, status: &str, completed: &str, observations: &[Value]) -> Value {
    json!({
        "id": id,
        "project": project,
        "provider": "made-up-keywords",
        "capability": "keywords",
        "input": { "seed": "salon booking" },
        "series": "2020202020202020202020202020202020202020202020202020202020202020",
        "status": status,
        "observations": observations,
        "recommendations": [],
        "created_at": "2026-11-01T07:00:00Z",
        "completed_at": completed,
    })
}

/// An older run, the newest completed one, and a failed run after both.
fn keyword_research(project: Uuid, workspace: &str) -> String {
    let older = [keyword("salon booking app", 5_000)];
    let newest = [
        keyword("salon booking app", 880),
        keyword("salon booking app reviews", 170),
        keyword("booking", 12_000),
        keyword("barber booking app", 320),
        json!({ "kind": "keyword", "label": "salon software", "value": "high" }),
        json!({ "kind": "rank", "label": "salon booking app", "value": 4 }),
    ];
    let failed = [keyword("salon booking app", 1)];
    json!({
        "now": "2026-11-20T09:00:00Z",
        "projects": [{ "id": project, "workspace": workspace }],
        "operations": [{ "provider": "made-up-keywords", "capability": "keywords" }],
        "runs": [
            run(OLDER, project, "completed", "2026-11-02T07:00:00Z", &older),
            run(NEWEST, project, "completed", "2026-11-09T07:00:00Z", &newest),
            run(FAILED, project, "failed", "2026-11-16T07:00:00Z", &failed),
        ],
    })
    .to_string()
}

impl Server {
    async fn volume(&self, prompt: Uuid) -> (StatusCode, Value) {
        let path = format!("/prompts/{prompt}/volume");
        self.send(&self.owner, Method::GET, &path, None).await
    }
}

#[tokio::test]
async fn a_prompt_gets_a_range_from_the_phrases_that_match_it() {
    let server = super::server_with_research(keyword_research).await;
    let (status, volume) = server.volume(server.setup.prompt).await;
    assert_eq!(status, StatusCode::OK, "{volume}");
    assert_eq!(
        volume["range"],
        json!({ "low": 8, "high": 220 }),
        "{volume}"
    );
    assert_eq!(
        volume["phrases"],
        json!([
            { "phrase": "salon booking app", "monthlySearches": 880, "matchedBy": "prompt_words" },
            { "phrase": "salon booking app reviews", "monthlySearches": 170, "matchedBy": "engine_search" },
        ]),
        "the newest completed run, its own words or an engine's search; one word, other words and no number do not count"
    );
    assert_eq!(volume["research"]["id"], json!(NEWEST));
    assert_eq!(volume["research"]["provider"], json!("made-up-keywords"));
    assert_eq!(
        volume["research"]["completedAt"],
        json!("2026-11-09T07:00:00.000Z")
    );
    assert_eq!(
        (&volume["reason"], &volume["sentence"]),
        (&Value::Null, &Value::Null)
    );
    let method = volume["method"].as_str().unwrap_or_default();
    assert!(
        method.starts_with("A rough range, never a measure: from 5%"),
        "{method}"
    );
}

#[tokio::test]
async fn a_prompt_without_data_says_why() {
    let server = super::server_with_research(keyword_research).await;
    let body = json!({ "text": "Where to buy hair dye in bulk" });
    let (status, added) = server
        .send(&server.owner, Method::POST, "/prompts", Some(body))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{added}");
    let id: Uuid = added["id"]
        .as_str()
        .and_then(|id| id.parse().ok())
        .expect("an id");
    let (status, volume) = server.volume(id).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (&volume["range"], &volume["reason"], &volume["phrases"]),
        (&Value::Null, &json!("no_match"), &json!([]))
    );
    assert_eq!(
        volume["research"]["id"],
        json!(NEWEST),
        "the run read is named"
    );

    let unknown = Uuid::from_u128(7);
    let (status, refused) = server.volume(unknown).await;
    assert_eq!(
        (status, &refused["code"]),
        (StatusCode::NOT_FOUND, &json!("not_found"))
    );

    let empty = super::server_with_research(|project, workspace| {
        json!({
            "now": "2026-11-20T09:00:00Z",
            "projects": [{ "id": project, "workspace": workspace }],
        })
        .to_string()
    })
    .await;
    let (_, volume) = empty.volume(empty.setup.prompt).await;
    assert_eq!(
        (&volume["range"], &volume["reason"], &volume["research"]),
        (&Value::Null, &json!("no_research"), &Value::Null)
    );

    let without = super::server().await;
    let (status, volume) = without.volume(without.setup.prompt).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(volume["reason"], json!("research_off"));
    let sentence = volume["sentence"].as_str().unwrap_or_default();
    assert!(
        sentence.starts_with("Keyword research is not on"),
        "{sentence}"
    );
}
