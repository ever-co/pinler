// SPDX-License-Identifier: Apache-2.0
//! The provider the plugin registers.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_plugin_api::client::log_only;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::not_offered;
use ever_pinler_research_provider_api::{
    KeywordOverview, KeywordOverviewRequest, Plan, ResearchProvider, RunRequest, RunResult,
    ServedRun,
};

use crate::operations;

/// Research with one account of the supplier.
#[derive(Debug)]
pub(crate) struct SearchApiProvider {
    host: HostHandle,
}

impl SearchApiProvider {
    pub(crate) const fn new(host: HostHandle) -> Self {
        Self { host }
    }
}

#[async_trait]
impl ResearchProvider for SearchApiProvider {
    async fn plan(&self, _: &Call, request: RunRequest) -> Answer<Plan> {
        operations::plan(&request)
    }

    async fn run(&self, _: &Call, request: RunRequest) -> Answer<RunResult> {
        operations::run(&self.host, &request)
            .await
            .map_err(log_only)
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }

    async fn run_served(&self, _: &Call, _: ServedRun) -> Answer<RunResult> {
        Err(not_offered("run-served"))
    }

    async fn keyword_overview(
        &self,
        _: &Call,
        _: KeywordOverviewRequest,
    ) -> Answer<KeywordOverview> {
        Err(not_offered("keyword-overview"))
    }
}
