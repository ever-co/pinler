// SPDX-License-Identifier: Apache-2.0
//! The page of all projects of a workspace with more projects than a page of the project list holds.

use std::sync::Arc;

use axum::http::StatusCode;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_projects_api::{ProjectId, Projects};
use ever_pinler_research_data_api::ResearchData;
use ever_pinler_test_utils::{operator_of, two_workspaces};
use uuid::Uuid;

use super::{a_project, answer_of, get, projects, ranks};
use crate::OverviewModule;

/// The lines of the page, and how often the module of ranks was asked, for a workspace with so many projects.
async fn read(count: usize) -> (Vec<String>, usize) {
    let database = TestDatabase::migrated([]).await;
    let [acme, _] = two_workspaces();
    let registry = projects();
    for number in 1..count {
        let id = ProjectId(Uuid::from_u128(0x9_0000 + number as u128));
        registry.add(a_project(&acme, id, &format!("Site{number:03}")));
    }
    let ranks = ranks();
    let host = TestHost::new(database.app().await)
        .offer::<dyn Projects>(Arc::new(registry))
        .offer::<dyn ResearchData>(Arc::new(ranks.clone()));
    let caller = operator_of(&acme);
    let asked = get("/v1/portfolio?days=7");
    let answer = host.send(&OverviewModule, Some(&caller), asked).await;
    let (status, answer) = answer_of(answer).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let lines = answer["projects"].as_array().expect("a list");
    let names = lines.iter().map(|line| {
        let is_measured = !line["keywords"].is_null();
        assert_eq!(is_measured, line["name"] == "Acme", "{line}");
        line["name"].as_str().expect("a name").to_owned()
    });
    (names.collect(), ranks.asked().len())
}

/// A source is asked once for 200 projects, so its queries do not grow with them. What they cost with the real tables is
/// measured in `crates/api/tests/overview.rs`.
#[tokio::test]
async fn a_source_is_asked_once_for_every_200_projects() {
    for (count, questions) in [(1, 1), (199, 1), (200, 1), (201, 2)] {
        let (mut names, asked) = read(count).await;
        assert_eq!(asked, questions, "with {count} projects");
        assert_eq!(names.len(), count);
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count, "each project once");
    }
}

#[tokio::test]
async fn a_workspace_without_a_project_has_an_empty_page() {
    let database = TestDatabase::migrated([]).await;
    let ranks = ranks();
    let host = TestHost::new(database.app().await)
        .offer::<dyn Projects>(Arc::new(projects()))
        .offer::<dyn ResearchData>(Arc::new(ranks.clone()));
    let [mut acme, _] = two_workspaces();
    acme.id = WorkspaceId(Uuid::from_u128(0xE));
    let caller = operator_of(&acme);
    let answer = host.send(&OverviewModule, Some(&caller), get("/v1/portfolio"));
    let (status, answer) = answer_of(answer.await).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(answer["projects"], serde_json::json!([]));
    assert_eq!(ranks.asked(), [""; 0], "nobody was asked");
}
