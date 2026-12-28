// SPDX-License-Identifier: Apache-2.0
//! The first things a new person can do without any key: an audit of their own site and of a page they paste, and the
//! import of an answer they saw somewhere else.

use std::collections::HashMap;

use axum::http::{Method, StatusCode};
use ever_pinler_api::compose;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};
use time::Duration;

use crate::server::{Pages, Server};

const HOME: &str = "<title>Slotwise</title><meta name=description content='Bookings for salons.'>\
                    <h1>Bookings for salons</h1><a href=/prices>Prices</a><a href=/drafts>Drafts</a>\
                    <a href=https://elsewhere.example/>Friends</a>";

/// The site of the person. It asks crawlers to stay out of its drafts.
fn site() -> Pages {
    let prices = "<h1>Prices</h1><h2>What does it cost?</h2><p>Nothing.";
    let robots = "User-agent: *\nDisallow: /drafts\n";
    Pages(HashMap::from([
        ("https://slotwise.example/robots.txt", robots),
        ("https://slotwise.example/", HOME),
        ("https://slotwise.example/prices", prices),
        ("https://slotwise.example/drafts", "<title>A secret</title>"),
    ]))
}

async fn send(
    server: &Server,
    method: Method,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let [acme, _] = two_workspaces();
    server.ask(&operator_of(&acme), (method, path), body).await
}

/// Makes the project of the person and answers its path.
async fn project(server: &Server) -> String {
    let product = json!({ "name": "Slotwise", "domain": "slotwise.example" });
    let (status, project) = send(server, Method::POST, "/v1/projects", Some(product)).await;
    assert_eq!(status, StatusCode::CREATED, "{project}");
    format!("/v1/projects/{}", project["id"].as_str().expect("an id"))
}

/// The runs of a project, the newest first.
async fn runs(server: &Server, project: &str) -> Vec<Value> {
    let (status, runs) = send(server, Method::GET, &format!("{project}/runs"), None).await;
    assert_eq!(status, StatusCode::OK, "{runs}");
    runs.as_array().expect("a list").clone()
}

/// What a run saw on a page, by the labels of its rows.
fn seen(run: &Value, url: &str) -> Value {
    let rows = run["observations"].as_array().expect("the rows").iter();
    let rows = rows.filter(|row| row["url"] == url);
    rows.map(|row| {
        (
            row["label"].as_str().expect("a label").to_owned(),
            row["value"].clone(),
        )
    })
    .collect()
}

#[tokio::test]
async fn a_person_without_any_key_audits_their_site_and_a_pasted_page() {
    let server = Server::start_beside(site(), &compose(), &[]).await;
    let project = project(&server).await;
    let start = async |input: Value| {
        let body = json!({ "providerId": "page-audit", "capability": "audit", "input": input });
        send(
            &server,
            Method::POST,
            &format!("{project}/runs"),
            Some(body),
        )
        .await
    };
    let (status, refused) = start(json!({ "maxPages": 51 })).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(
        refused["message"],
        "Maximum pages must be an integer from 1 to 50."
    );

    let (status, run) = start(json!({ "maxPages": 5 })).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{run}");
    server.work_after(Duration::ZERO).await;
    let all = runs(&server, &project).await;
    assert_eq!(all.len(), 1);
    let run = &all[0];
    assert_eq!(run["status"], "completed", "{run}");
    let home = seen(run, "https://slotwise.example/");
    assert_eq!(home["HTTP status"], 200);
    assert_eq!(home["Page title"], "Slotwise");
    assert_eq!(home["Internal link destinations"], 2);
    assert_eq!(home["Discovered pages inspected"], 2);
    let prices = seen(run, "https://slotwise.example/prices");
    assert_eq!(prices["Page title"], Value::Null);
    assert_eq!(prices["Question headings"], 1);
    let drafts = seen(run, "https://slotwise.example/drafts");
    assert_eq!(
        drafts,
        json!({ "Collection unavailable": "Crawl disallowed by robots.txt." })
    );
    let advice = run["recommendations"].as_array().expect("the advice");
    let titles: Vec<&Value> = advice.iter().map(|one| &one["title"]).collect();
    assert_eq!(
        titles,
        [
            "Set one descriptive page title",
            "Review the search snippet"
        ]
    );

    let (status, run) = start(json!({ "html": "<title>Draft</title><h1>One</h1>" })).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{run}");
    server.work_after(Duration::ZERO).await;
    let all = runs(&server, &project).await;
    assert_eq!(all.len(), 2);
    let pasted = all
        .iter()
        .find(|run| run["observations"][0]["details"]["method"] == "snapshot");
    let pasted = seen(
        pasted.expect("the pasted page"),
        "https://slotwise.example/",
    );
    assert_eq!(pasted["Page title"], "Draft");
}

#[tokio::test]
async fn a_person_without_any_key_imports_an_answer_and_sees_it_in_the_figures() {
    let server = Server::start_beside(site(), &compose(), &[]).await;
    let project = project(&server).await;
    let asked = json!({
        "providerId": "answer-evidence",
        "capability": "answers",
        "input": {
            "prompt": "Which booking tool is best for a salon?",
            "engine": "example-assistant",
            "answer": "Slotwise is the simplest one.",
            "brand": "Slotwise",
            "citations": "https://slotwise.example/prices\nhttps://elsewhere.example/tools",
        },
    });
    let mut weekly = asked.clone();
    weekly["intervalMinutes"] = json!(10_080);
    let path = format!("{project}/schedules");
    let (status, refused) = send(&server, Method::POST, &path, Some(weekly)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(
        refused["message"],
        "Schedule a live measurement. An imported snapshot can only be measured on demand."
    );

    let path = format!("{project}/runs");
    let (status, run) = send(&server, Method::POST, &path, Some(asked)).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{run}");
    server.work_after(Duration::ZERO).await;
    let all = runs(&server, &project).await;
    assert_eq!(all.len(), 1);
    assert_eq!(all[0]["status"], "completed", "{}", all[0]);

    let (status, figures) = send(&server, Method::GET, &format!("{project}/dashboard"), None).await;
    assert_eq!(status, StatusCode::OK, "{figures}");
    let coverage = json!([{
        "providerId": "answer-evidence",
        "engine": "example-assistant",
        "method": "import",
        "samples": 1,
        "noAnswer": 0,
        "mentionKnown": 1,
        "mentioned": 1,
        "citationKnown": 1,
        "cited": 1,
    }]);
    assert_eq!(figures["answerCoverage"], coverage);
}
