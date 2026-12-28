// SPDX-License-Identifier: Apache-2.0
//! For tests: `submissions.profiles` in memory, a made-up profile, and the suite the fake and the module both pass.
#![expect(
    clippy::expect_used,
    reason = "only tests use this module, and a test stops where it fails"
)]
pub mod conformance;
mod fake;

pub use fake::FakeSubmissions;

use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::TEST_NOW;

use crate::{Pricing, ProductKind, ProductProfile};

/// A made-up profile of a project, saved once at [`TEST_NOW`], with a website and a repository and no facts.
#[must_use]
pub fn made_up_profile(project: ProjectId) -> ProductProfile {
    ProductProfile {
        project_id: project,
        revision: 1,
        name: "Pg Bridge".to_owned(),
        kind: ProductKind::McpServer,
        summary: "Query PostgreSQL databases from any MCP client.".to_owned(),
        description: "A server that exposes read-only PostgreSQL queries.".to_owned(),
        website_url: Some("https://pg-bridge.example.com".to_owned()),
        repository_url: Some("https://github.com/example-org/pg-bridge".to_owned()),
        license: Some("MIT".to_owned()),
        pricing: Pricing::OpenSource,
        open_source: true,
        categories: vec!["databases".to_owned()],
        facts: None,
        facts_read_at: None,
        created_at: TEST_NOW,
        updated_at: TEST_NOW,
    }
}
