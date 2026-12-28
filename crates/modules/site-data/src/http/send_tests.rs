// SPDX-License-Identifier: Apache-2.0
//! Sending rows of the opportunities to research and the content plan, on the fixed set of `opportunity_tests`, with
//! the fakes of both contracts; without them no target is offered.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_content_api::ContentPlan;
use ever_pinler_content_api::testing::{FakeContent, SAMPLE as CONTENT_SAMPLE};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_api::Research;
use ever_pinler_research_api::testing::{FakeResearch, SAMPLE as RESEARCH_SAMPLE};
use ever_pinler_research_api::{Priority, RunId};
use ever_pinler_site_source_api::fake::FakeSource;
use serde_json::{Value, json};
use uuid::Uuid;

use super::opportunity_tests::{GUIDE, filled_with};
use super::tests::{Server, sample_server, server_offering};

/// The project of the fakes' files, which the test server's project takes the place of.
const FILE_PROJECT: &str = "01955000-0000-7000-8000-00000000d001";

struct Sent {
    server: Server,
    research: FakeResearch,
    content: FakeContent,
}

async fn with_both() -> Sent {
    let project = Uuid::from_u128(0x5173).to_string();
    let research = RESEARCH_SAMPLE.replace(FILE_PROJECT, &project);
    let research = FakeResearch::from_file(&research).expect("the research file");
    let content = CONTENT_SAMPLE.replace(FILE_PROJECT, &project);
    let content = FakeContent::from_file(&content).expect("the content file");
    let (offered_research, offered_content) = (research.clone(), content.clone());
    let more = move |host: ever_pinler_module_api::testing::TestHost| {
        host.offer::<dyn Research>(Arc::new(offered_research))
            .offer::<dyn ContentPlan>(Arc::new(offered_content))
    };
    let source = FakeSource::sample().expect("the sample");
    let server = server_offering(source, None, more).await;
    Sent {
        server: filled_with(server).await,
        research,
        content,
    }
}

async fn send(server: &Server, to: &str, rows: Value) -> (StatusCode, Value) {
    let body = json!({ "to": to, "rows": rows });
    let path = "/search/opportunities/send";
    server.send(Method::POST, path, Some(body)).await
}

fn run_of(answer: &Value) -> RunId {
    let id = answer["run"].as_str().and_then(|id| id.parse().ok());
    RunId(id.expect("a run"))
}

#[tokio::test]
async fn without_research_or_content_no_target_is_offered() {
    let server = filled_with(sample_server().await).await;
    let (status, answer) = server
        .send(Method::GET, "/search/opportunities", None)
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["sendTo"], json!([]));
    let row = json!([{ "kind": "new_query", "query": "boots sale" }]);
    let (status, refused) = send(&server, "actions", row).await;
    assert_ne!(status, StatusCode::OK, "{refused}");
}

#[tokio::test]
async fn rows_become_open_actions_with_the_advice_of_their_kind() {
    let sent = with_both().await;
    let (_, listed) = sent
        .server
        .send(Method::GET, "/search/opportunities", None)
        .await;
    assert_eq!(listed["sendTo"], json!(["actions", "keywords", "content"]));
    let rows = json!([
        { "kind": "losing_clicks", "page": GUIDE },
        { "kind": "almost_there", "query": "red boots" },
    ]);
    let (status, answer) = send(&sent.server, "actions", rows).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["added"], 2);
    let run = sent
        .research
        .run(run_of(&answer))
        .expect("the recorded run");
    assert_eq!(run.project, ProjectId::from(Uuid::from_u128(0x5173)));
    assert_eq!(run.capability, "search-opportunities");
    let observed: Vec<(&str, &str)> = run
        .observations
        .iter()
        .map(|one| (one.kind.as_str(), one.label.as_str()))
        .collect();
    assert_eq!(observed, [("page", GUIDE), ("keyword", "red boots")]);
    let advice: Vec<(&str, Option<Priority>, &[u64])> = run
        .recommendations
        .iter()
        .map(|one| (one.title.as_str(), one.priority, one.evidence.as_slice()))
        .collect();
    let expected: [(&str, Option<Priority>, &[u64]); 2] = [
        ("Refresh the page.", None, &[0]),
        ("Improve the page that ranks for this query.", None, &[1]),
    ];
    assert_eq!(advice, expected);
    let reason = &run.recommendations[0].reason;
    let words = "https://example.com/guide: 20 clicks from 300 impressions in the last 28 days, average position 3, 30 clicks in the 28 days before.";
    assert_eq!(reason, words);
}

#[tokio::test]
async fn rows_with_a_query_become_findings_to_track_or_headlines() {
    let sent = with_both().await;
    let rows = json!([{ "kind": "new_query", "query": "boots sale" }]);
    let (status, answer) = send(&sent.server, "keywords", rows.clone()).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let finding = json!([{ "query": "boots sale", "page": null, "place": 0 }]);
    assert_eq!(
        (&answer["added"], &answer["findings"]),
        (&json!(0), &finding)
    );
    let run = sent
        .research
        .run(run_of(&answer))
        .expect("the recorded run");
    assert_eq!(run.observations[0].kind, "keyword");
    assert!(run.recommendations.is_empty(), "no action for a keyword");

    let both = json!([
        { "kind": "almost_there", "query": "red boots" },
        { "kind": "new_query", "query": "boots sale" },
    ]);
    let (status, answer) = send(&sent.server, "content", both.clone()).await;
    assert_eq!(
        (status, &answer["added"]),
        (StatusCode::OK, &json!(2)),
        "{answer}"
    );
    let project = ProjectId::from(Uuid::from_u128(0x5173));
    let planned = sent.content.planned(project);
    assert_eq!(planned[1..], ["red boots", "boots sale"]);
    let (_, again) = send(&sent.server, "content", both).await;
    assert_eq!(
        (&again["added"], &again["skipped"][0]["code"]),
        (&json!(0), &json!("duplicate-headline"))
    );
}

#[tokio::test]
async fn wrong_rows_are_refused_with_their_sentence() {
    let sent = with_both().await;
    let page = json!([{ "kind": "losing_clicks", "page": GUIDE }]);
    let (status, refused) = send(&sent.server, "keywords", page).await;
    let sentence = "Only rows with a query can become a tracked keyword or a headline.";
    assert_eq!(
        (status, &refused["message"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!(sentence))
    );
    let gone = json!([{ "kind": "almost_there", "query": "nobody asks this" }]);
    let (status, refused) = send(&sent.server, "actions", gone).await;
    let sentence = "A row is no longer among the opportunities. Load them again.";
    assert_eq!(
        (status, &refused["message"]),
        (StatusCode::UNPROCESSABLE_ENTITY, &json!(sentence))
    );
    let (status, _) = send(&sent.server, "actions", json!([])).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = send(&sent.server, "elsewhere", json!([{ "kind": "decaying" }])).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = send(&sent.server, "actions", json!([{ "kind": "thin" }])).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(
        sent.research
            .asked()
            .iter()
            .all(|line| !line.starts_with("record"))
    );
}
