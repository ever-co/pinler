// SPDX-License-Identifier: Apache-2.0
//! What every implementation of `mentions.sender@1` holds to. The fake and the module run the same suite.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::principal::Workspace;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{call_in, two_workspaces};

use crate::Mentions;

/// What the suite needs of the service it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The service under test.
    fn service(&self) -> Arc<dyn Mentions>;

    /// A project of this workspace whose pitches are sent under this name.
    async fn with_sender(&self, workspace: &Workspace, name: &str) -> ProjectId;

    /// A project of this workspace for which nobody saved a sender.
    async fn without_sender(&self, workspace: &Workspace) -> ProjectId;
}

/// Runs the whole suite.
pub async fn service(bench: &dyn Bench) {
    let [acme, birch] = two_workspaces();
    let saved = bench.with_sender(&acme, "Marie Laurent").await;
    let empty = bench.without_sender(&acme).await;
    let service = bench.service();
    for (workspace, project, expected, case) in [
        (&acme, saved, Some("Marie Laurent"), "a saved name"),
        (&acme, empty, None, "nobody saved one"),
        (&birch, saved, None, "a project of another workspace"),
    ] {
        let found = service.sender_name(&call_in(workspace), project).await;
        let found = found.expect("an answer");
        assert_eq!(found.as_deref(), expected, "{case}");
    }
}
