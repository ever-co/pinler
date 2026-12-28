// SPDX-License-Identifier: Apache-2.0
//! The supplier behind `research.provider@1`.

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_plugin_api::client::log_only;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::not_offered;
use ever_pinler_research_provider_api::{
    KeywordOverview, KeywordOverviewRequest, Plan, ResearchProvider, RunRequest, RunResult,
    ServedRun,
};

use crate::{operations, overview};

/// DataForSEO with the account of its handle.
#[derive(Debug, Clone)]
pub struct DataForSeoProvider {
    host: HostHandle,
}

impl DataForSeoProvider {
    /// The supplier of this handle.
    #[must_use]
    pub const fn new(host: HostHandle) -> Self {
        Self { host }
    }
}

#[async_trait]
impl ResearchProvider for DataForSeoProvider {
    async fn plan(&self, _: &Call, request: RunRequest) -> Answer<Plan> {
        operations::plan(&request, self.host.now().date())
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
        request: KeywordOverviewRequest,
    ) -> Answer<KeywordOverview> {
        overview::keyword_overview(&self.host, request).await
    }
}
