// SPDX-License-Identifier: Apache-2.0
//! What every implementation of `submissions.profiles@1` holds to. The fake and the module run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn the_profiles_stay_in_their_workspace() {
//!     conformance::service(&ModuleBench::new().await).await;
//! }
//! ```

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::principal::Workspace;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{call_in, two_workspaces};

use crate::{ListingTerms, Submissions, no_profile, no_profile_for_terms, project_not_found};

/// What the suite needs of the service it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The service under test.
    fn service(&self) -> Arc<dyn Submissions>;

    /// A project of this workspace whose profile was saved as [`super::made_up_profile`] gives it.
    async fn with_profile(&self, workspace: &Workspace) -> ProjectId;

    /// A project of this workspace without a profile.
    async fn without_profile(&self, workspace: &Workspace) -> ProjectId;
}

/// Runs the whole suite.
pub async fn service(bench: &dyn Bench) {
    let [acme, birch] = two_workspaces();
    let saved = bench.with_profile(&acme).await;
    let empty = bench.without_profile(&acme).await;
    let service = bench.service();
    a_saved_profile_is_read(&*service, &acme, saved).await;
    a_project_without_a_profile_says_so(&*service, &acme, empty).await;
    another_workspace_finds_nothing(&*service, &birch, saved).await;
}

async fn a_saved_profile_is_read(
    service: &dyn Submissions,
    workspace: &Workspace,
    project: ProjectId,
) {
    let call = call_in(workspace);
    let found = service.find(&call, project).await.expect("an answer");
    let found = found.expect("a project").expect("a profile");
    let expected = super::made_up_profile(project);
    assert_eq!(found.project_id, project);
    assert_eq!(found.revision, 1, "a first save is revision 1");
    assert_eq!(
        (&found.name, &found.summary, &found.website_url),
        (&expected.name, &expected.summary, &expected.website_url)
    );
    let read = service.read(&call, project).await.expect("an answer");
    assert_eq!(read, Ok(found.clone()));
    let terms = service
        .listing_terms(&call, project)
        .await
        .expect("an answer");
    let expected_terms = ListingTerms {
        name: "Pg Bridge".to_owned(),
        terms: vec![
            "Pg Bridge".to_owned(),
            "pg-bridge.example.com".to_owned(),
            "github.com/example-org/pg-bridge".to_owned(),
        ],
        addresses: vec![
            "pg-bridge.example.com".to_owned(),
            "github.com/example-org/pg-bridge".to_owned(),
        ],
    };
    assert_eq!(terms, Ok(expected_terms));
}

async fn a_project_without_a_profile_says_so(
    service: &dyn Submissions,
    workspace: &Workspace,
    project: ProjectId,
) {
    let call = call_in(workspace);
    let found = service.find(&call, project).await.expect("an answer");
    assert_eq!(found, Ok(None));
    let read = service.read(&call, project).await.expect("an answer");
    assert_eq!(read, Err(no_profile()));
    let terms = service
        .listing_terms(&call, project)
        .await
        .expect("an answer");
    assert_eq!(terms, Err(no_profile_for_terms()));
}

async fn another_workspace_finds_nothing(
    service: &dyn Submissions,
    other: &Workspace,
    project: ProjectId,
) {
    let call = call_in(other);
    let found = service.find(&call, project).await.expect("an answer");
    assert_eq!(found, Err(project_not_found()));
    let read = service.read(&call, project).await.expect("an answer");
    assert_eq!(read, Err(project_not_found()));
    let terms = service
        .listing_terms(&call, project)
        .await
        .expect("an answer");
    assert_eq!(terms, Err(project_not_found()));
}
