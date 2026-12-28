// SPDX-License-Identifier: Apache-2.0
//! The two suppliers behind `research.provider@1`.

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_plugin_api::client::log_only;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::not_offered;
use ever_pinler_research_provider_api::{
    KeywordOverview, KeywordOverviewRequest, Plan, ResearchProvider, RunRequest, RunResult,
    ServedRun, UNKNOWN_OPERATION, UNSUPPORTED,
};

use crate::Google;
use crate::account::Account;
use crate::report::{self, Period};

/// One of the two, with the account of its handle.
#[derive(Debug, Clone)]
pub(crate) struct GoogleProvider {
    google: Google,
    host: HostHandle,
}

impl GoogleProvider {
    pub(crate) const fn new(google: Google, host: HostHandle) -> Self {
        Self { google, host }
    }

    fn has(&self, request: &RunRequest) -> bool {
        request.operation == self.google.operation()
    }
}

#[async_trait]
impl ResearchProvider for GoogleProvider {
    async fn plan(&self, _: &Call, request: RunRequest) -> Answer<Plan> {
        if !self.has(&request) {
            let log = format!("no offer {}", request.operation);
            return Err(CallError::permanent("unknown_operation", log).person(UNKNOWN_OPERATION));
        }
        Period::read(&request, self.host.now()).map(|_| Plan::FREE)
    }

    async fn run(&self, _: &Call, request: RunRequest) -> Answer<RunResult> {
        if !self.has(&request) {
            return Err(CallError::permanent("unknown_operation", UNSUPPORTED));
        }
        let found = report::run(self.google, &self.host, &request).await;
        found.map_err(log_only)
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        let account = Account::of(self.google, &self.host);
        Ok(account.and_then(|account| account.is_whole()).is_ok())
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
