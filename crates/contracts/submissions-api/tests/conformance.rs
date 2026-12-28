// SPDX-License-Identifier: Apache-2.0
//! The fake keeps the rules every implementation keeps, and reads its projects from a file.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::IdGenerator as _;
use ever_pinler_core::principal::Workspace;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_submissions_api::testing::conformance::{self, Bench};
use ever_pinler_submissions_api::testing::{FakeSubmissions, made_up_profile};
use ever_pinler_submissions_api::{Submissions, no_profile};
use ever_pinler_test_utils::{CountedIds, call_in, two_workspaces};
use serde_json::json;

struct FakeBench {
    fake: FakeSubmissions,
    ids: CountedIds,
}

#[async_trait]
impl Bench for FakeBench {
    fn service(&self) -> Arc<dyn Submissions> {
        Arc::new(self.fake.clone())
    }

    async fn with_profile(&self, workspace: &Workspace) -> ProjectId {
        let project = ProjectId(self.ids.next());
        self.fake
            .add_profile(workspace.id, made_up_profile(project));
        project
    }

    async fn without_profile(&self, workspace: &Workspace) -> ProjectId {
        let project = ProjectId(self.ids.next());
        self.fake.add_project(workspace.id, project);
        project
    }
}

#[tokio::test]
async fn the_fake_keeps_the_rules_of_the_service() {
    let bench = FakeBench {
        fake: FakeSubmissions::default(),
        ids: CountedIds::default(),
    };
    conformance::service(&bench).await;
}

#[tokio::test]
async fn the_fake_reads_its_projects_from_a_file() {
    let [acme, _] = two_workspaces();
    let ids = CountedIds::default();
    let saved = ProjectId(ids.next());
    let empty = ProjectId(ids.next());
    let file = json!([
        { "workspaceId": acme.id, "projectId": saved, "profile": made_up_profile(saved) },
        { "workspaceId": acme.id, "projectId": empty, "profile": null }
    ]);
    let fake = FakeSubmissions::default();
    fake.load(&file.to_string()).expect("a file of projects");
    let call = call_in(&acme);
    let read = fake.read(&call, saved).await.expect("an answer");
    assert_eq!(read, Ok(made_up_profile(saved)));
    let none = fake.read(&call, empty).await.expect("an answer");
    assert_eq!(none, Err(no_profile()));
    let wrong = fake.load(r#"[{ "projectId": "x" }]"#);
    assert!(wrong.is_err(), "a file that holds no projects");
}
