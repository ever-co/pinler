// SPDX-License-Identifier: Apache-2.0
//! The module serves `reports.project@1` as the contract suite asks, directly and over JSON.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Contract;
use ever_pinler_core::principal::Workspace;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_reports_api::Reports;
use ever_pinler_reports_api::testing::conformance::{self, Bench};

use crate::support::start;
use crate::world::{GAPS, QUIET};

struct ModuleBench {
    served: Arc<dyn Reports>,
}

#[async_trait]
impl Bench for ModuleBench {
    fn reports(&self) -> Arc<dyn Reports> {
        self.served.clone()
    }

    async fn project_with_gaps(&self, _: &Workspace) -> ProjectId {
        ProjectId(GAPS)
    }

    async fn project_without_answers(&self, _: &Workspace) -> ProjectId {
        ProjectId(QUIET)
    }
}

#[tokio::test]
async fn the_module_passes_the_suite_of_its_contract() {
    let running = start(&[]).await;
    let served = running.reports().await;
    let over_json =
        <dyn Reports as Contract>::remote(<dyn Reports as Contract>::endpoint(served.clone()));
    for bench in [ModuleBench { served }, ModuleBench { served: over_json }] {
        conformance::reading(&bench).await;
        conformance::empty(&bench).await;
        conformance::isolation(&bench).await;
        conformance::limits(&bench).await;
    }
}
