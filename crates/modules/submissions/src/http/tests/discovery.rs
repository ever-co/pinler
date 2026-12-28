// SPDX-License-Identifier: Apache-2.0
//! The weekly look for new destinations: the first look takes stock, a later one keeps what it had not seen and
//! records it for the alert, and every look queues the next one.

use axum::http::StatusCode;
use ever_pinler_core::principal::Workspace;
use ever_pinler_jobs::{Job, JobHandler as _};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use serde_json::Value;
use time::Duration;

use super::check::research as runs;
use super::ranking::{LIST, research};
use super::{Server, Setup, built};
use crate::SubmissionsModule;
use crate::discovery::Discover;
use crate::tables::kinds::State as EntryState;

impl Server {
    /// Runs the newest queued look, as the worker would.
    async fn look_now(&self) -> Job {
        let cx = self.host.context(&SubmissionsModule);
        let jobs = self.host.jobs();
        let newest = jobs
            .iter()
            .rfind(|job| job.kind.to_string() == "discover-destinations")
            .cloned()
            .expect("a queued look");
        Discover.run(&cx, &newest).await.expect("the look ran");
        newest
    }

    async fn found(&self, workspace: &Workspace, project: ProjectId) -> Value {
        let path = format!(
            "/v1/projects/{}/destination-candidates/found",
            project.uuid()
        );
        let (status, found) = self.read(workspace, &path).await;
        assert_eq!(status, StatusCode::OK, "{found}");
        found
    }
}

/// The keys of the destinations found, in the order of the answer.
fn keys(found: &Value) -> Vec<&str> {
    let destinations = found["destinations"].as_array().into_iter().flatten();
    destinations.filter_map(|one| one["key"].as_str()).collect()
}

#[tokio::test]
async fn the_weekly_look_takes_stock_then_records_what_it_had_not_seen() {
    let [acme, _] = two_workspaces();
    let recorded = runs(&acme);
    let server = built(Setup {
        research_data: Some(research(&acme)),
        research: Some(recorded.clone()),
        ..Setup::default()
    })
    .await;
    let project = server.profiled(&acme).await;
    let before = server.found(&acme, project).await;
    assert_eq!(before["lookedAt"], Value::Null);
    assert_eq!(keys(&before), Vec::<&str>::new());

    let first = server.look_now().await;
    assert_eq!(first.record, Some(project.uuid()), "a look of the project");
    let stock = server.found(&acme, project).await;
    assert_eq!(
        keys(&stock),
        ["blog.example.net", "reviews.example.org"],
        "GitHub, the catalog and the product's own sites are left out"
    );
    let reviews = &stock["destinations"][1];
    assert_eq!(reviews["kind"], "site");
    assert_eq!(reviews["url"], "https://reviews.example.org");
    assert_eq!(reviews["mentions"], 5);
    assert_eq!(reviews["isNew"], false);
    assert_ne!(stock["lookedAt"], Value::Null);
    assert_ne!(stock["nextLookAt"], stock["lookedAt"]);
    assert_eq!(
        recorded.asked(),
        Vec::<String>::new(),
        "the first look takes stock"
    );

    let entry = server
        .in_state(&acme, project, LIST, EntryState::Draft)
        .await;
    server
        .lists_read(
            &acme,
            project,
            entry,
            &["menu-lists/Awesome-Coffee"],
            TEST_NOW,
        )
        .await;
    server.host.clock().advance(Duration::days(7));
    server.look_now().await;
    let found = server.found(&acme, project).await;
    assert_eq!(
        keys(&found),
        [
            "menu-lists/awesome-coffee",
            "blog.example.net",
            "reviews.example.org"
        ]
    );
    let list = &found["destinations"][0];
    assert_eq!(list["kind"], "list");
    assert_eq!(list["isNew"], true);
    assert_eq!(
        found["destinations"][2]["isNew"], false,
        "the first look took stock"
    );
    assert_eq!(list["url"], "https://github.com/menu-lists/Awesome-Coffee");
    assert_eq!(list["mentions"], 1);
    let blog = &found["destinations"][1];
    assert_ne!(blog["lastSeenAt"], blog["firstSeenAt"], "seen again");
    let records = recorded.asked();
    assert_eq!(records.len(), 1, "{records:?}");
    let record = records.first().cloned().unwrap_or_default();
    assert!(
        record.contains("\"capability\":\"destination-discovery\""),
        "{record}"
    );
    assert!(record.contains("menu-lists/awesome-coffee"), "{record}");
    assert!(!record.contains("reviews.example.org"), "only what is new");
}
