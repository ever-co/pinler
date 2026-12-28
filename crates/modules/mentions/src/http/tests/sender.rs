// SPDX-License-Identifier: Apache-2.0
//! What the module answers other modules about who writes for a project.

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_core::async_trait;
use ever_pinler_core::principal::Workspace;
use ever_pinler_mentions_api::Mentions;
use ever_pinler_mentions_api::testing::conformance;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::operator_of;
use serde_json::json;

use super::{Alone, a_project, alone, project_id, send};
use crate::MentionsModule;

struct Bench(Alone);

#[async_trait]
impl conformance::Bench for Bench {
    fn service(&self) -> Arc<dyn Mentions> {
        self.0.host.service::<dyn Mentions>(&MentionsModule)
    }

    async fn with_sender(&self, workspace: &Workspace, name: &str) -> ProjectId {
        self.0.projects.add(a_project(workspace, 1));
        let sender =
            json!({ "name": name, "company": null, "postalAddress": null, "optOut": null });
        let path = format!("/v1/projects/{}/outreach/sender", project_id(1).uuid());
        let caller = operator_of(workspace);
        let saved = send(&self.0.host, &caller, Method::PUT, &path, Some(sender)).await;
        assert_eq!(saved.0, StatusCode::OK, "{}", saved.1);
        project_id(1)
    }

    async fn without_sender(&self, workspace: &Workspace) -> ProjectId {
        self.0.projects.add(a_project(workspace, 2));
        project_id(2)
    }
}

#[tokio::test]
async fn the_sender_keeps_the_rules_of_its_contract() {
    conformance::service(&Bench(alone().await)).await;
}
