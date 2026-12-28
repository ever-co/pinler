// SPDX-License-Identifier: Apache-2.0
//! The provider each of the plugins registers.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_plugin_api::client::log_only;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::not_offered;
use ever_pinler_research_provider_api::{
    KeywordOverview, KeywordOverviewRequest, Plan, ResearchProvider, RunRequest, RunResult,
    ServedRun,
};

use crate::origin::origin;
use crate::{PrismGateway, page};

/// Questions to one gateway with one account.
#[derive(Debug)]
pub(crate) struct PrismProvider {
    gateway: PrismGateway,
    host: HostHandle,
}

impl PrismProvider {
    pub(crate) const fn new(gateway: PrismGateway, host: HostHandle) -> Self {
        Self { gateway, host }
    }
}

#[async_trait]
impl ResearchProvider for PrismProvider {
    async fn plan(&self, _: &Call, request: RunRequest) -> Answer<Plan> {
        page::plan(self.gateway, &request)
    }

    async fn run(&self, _: &Call, request: RunRequest) -> Answer<RunResult> {
        page::run(self.gateway, &self.host, &request)
            .await
            .map_err(log_only)
    }

    /// The host knows whether there is a key. Whether the operator said where the gateway stands is asked here.
    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        let variable = self.gateway.known().origin_variable;
        Ok(origin(&self.host, variable).is_ok())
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
