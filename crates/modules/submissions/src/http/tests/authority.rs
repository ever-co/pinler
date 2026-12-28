// SPDX-License-Identifier: Apache-2.0
//! The product site since the campaign started: its referring domains as they stood at the start, at the end of each
//! week since and now.

use axum::http::{Method, StatusCode};
use ever_pinler_core::principal::Workspace;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use serde_json::{Value, json};
use time::Duration;

use super::summary::research;
use super::{Server, Setup, built, the_profile};

impl Server {
    async fn authority(&self, workspace: &Workspace, project: ProjectId) -> Value {
        let caller = operator_of(workspace);
        let path = format!(
            "/v1/projects/{}/submissions/campaign/authority",
            project.uuid()
        );
        let (status, answer) = self.send(&caller, Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer
    }
}

#[tokio::test]
async fn the_product_site_is_followed_week_by_week_from_the_start_of_the_campaign() {
    let [acme, _] = two_workspaces();
    let readings = research(&acme);
    let server = built(Setup {
        research_data: Some(readings.clone()),
        ..Setup::default()
    })
    .await;
    let project = server.project(&acme);
    let caller = operator_of(&acme);
    let profile = format!("/v1/projects/{}/profile", project.uuid());
    let (status, saved) = server
        .send(&caller, Method::PUT, &profile, Some(the_profile()))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let none = server.authority(&acme, project).await;
    let expected = json!({ "site": "pg-bridge.example.com", "startedAt": null, "points": [] });
    assert_eq!(none, expected, "nothing to follow without a campaign");

    let path = format!("/v1/projects/{}/submission-campaign", project.uuid());
    let body = json!({ "paceCount": 2, "pacePer": "day" });
    let (status, saved) = server.send(&caller, Method::PUT, &path, Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    server.host.clock().advance(Duration::days(15));

    let followed = server.authority(&acme, project).await;
    let started = followed["startedAt"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(!started.is_empty(), "{followed}");
    let points = followed["points"].as_array().cloned().unwrap_or_default();
    assert_eq!(points.len(), 4, "the start, two weeks and now: {followed}");
    assert_eq!(points[0]["at"], started.as_str());
    let reading = json!({ "value": 30, "readAt": "2026-12-12", "runId": "00000000-0000-0000-0000-000000000007" });
    assert_eq!(points[3]["referringDomains"], reading);
    let asked = readings.asked();
    let as_of_start = asked
        .iter()
        .filter(|line| line.contains("until") && line.contains("pg-bridge.example.com"))
        .count();
    assert_eq!(
        as_of_start, 3,
        "the start and each week as they stood then: {asked:?}"
    );
}
