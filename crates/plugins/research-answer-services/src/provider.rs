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

use crate::{AnswerService, answers};

/// Questions to one service with one account.
#[derive(Debug)]
pub(crate) struct ServiceProvider {
    service: AnswerService,
    host: HostHandle,
}

impl ServiceProvider {
    pub(crate) const fn new(service: AnswerService, host: HostHandle) -> Self {
        Self { service, host }
    }
}

#[async_trait]
impl ResearchProvider for ServiceProvider {
    async fn plan(&self, _: &Call, request: RunRequest) -> Answer<Plan> {
        answers::plan(&request)
    }

    async fn run(&self, _: &Call, request: RunRequest) -> Answer<RunResult> {
        answers::run(self.service, &self.host, &request)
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
