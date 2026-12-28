// SPDX-License-Identifier: Apache-2.0
//! The module serves `audits.history@1` as the contract suite asks, directly and over JSON.

use std::sync::Arc;

use ever_pinler_audits_api::testing::conformance::{self, Bench, Made};
use ever_pinler_audits_api::{AuditHistory, ProjectId};
use ever_pinler_core::contract::Contract;
use ever_pinler_core::scope::TenantScope;
use serde_json::{Value, json};
use time::Duration;
use uuid::Uuid;

use crate::support::{OTHER_PROJECT, PROJECT, Running, acme, start};

struct ModuleBench {
    served: Arc<dyn AuditHistory>,
    made: Made,
}

impl Bench for ModuleBench {
    fn history(&self) -> Arc<dyn AuditHistory> {
        self.served.clone()
    }

    fn made(&self) -> Made {
        self.made
    }
}

/// Starts a crawl of the shop an hour after the one before it.
async fn crawl(running: &Running, most_pages: u32) -> Uuid {
    running.later(Duration::hours(1));
    let path = format!("POST /v1/projects/{PROJECT}/crawls");
    let body = json!({ "pauseMs": 100, "parallel": 4, "mostPages": most_pages });
    let started: Value = running.done("owner acme", &path, Some(body)).await;
    let id = started["id"].as_str().expect("an id");
    id.parse().expect("an id")
}

#[tokio::test]
async fn the_module_passes_the_suite_of_its_history() {
    let running = start().await;
    let earlier = crawl(&running, 50).await;
    running.work().await;
    let later = crawl(&running, 50).await;
    running.work().await;
    let other_scope = crawl(&running, 2).await;
    running.work().await;
    let made = Made {
        project: ProjectId(PROJECT),
        other_project: ProjectId(OTHER_PROJECT),
        earlier,
        later,
        other_scope,
        running: crawl(&running, 50).await,
    };
    let scope = TenantScope::for_workspace(acme());
    let served = running.context().service::<dyn AuditHistory>(&scope).await;
    let served = served.expect("the service");
    let over_json = <dyn AuditHistory as Contract>::remote(
        <dyn AuditHistory as Contract>::endpoint(served.clone()),
    );
    for served in [served, over_json] {
        conformance::history(&ModuleBench { served, made }).await;
    }
}
