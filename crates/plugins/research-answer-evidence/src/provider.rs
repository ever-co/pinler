// SPDX-License-Identifier: Apache-2.0
//! The import behind `research.provider@1`.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_plugin_api::client::log_only;
use ever_pinler_plugin_api::plugin::not_offered;
use ever_pinler_research_provider_api::{
    KeywordOverview, KeywordOverviewRequest, Plan, ResearchProvider, RunRequest, RunResult,
    ServedRun, UNKNOWN_OPERATION,
};
use ever_pinler_supplier_evidence::{Method, Sample, analyze_answer, project_locale};

use crate::ANSWERS;
use crate::input::Pasted;

/// Reads pasted answers. It needs nothing of its host.
#[derive(Debug, Clone, Copy, Default)]
pub struct AnswerImport;

fn offered(request: &RunRequest) -> Answer<()> {
    if request.operation == ANSWERS {
        return Ok(());
    }
    let log = format!("no offer {}", request.operation);
    Err(CallError::permanent("unknown_operation", log).person(UNKNOWN_OPERATION))
}

fn read(request: &RunRequest) -> Answer<RunResult> {
    offered(request)?;
    let pasted = Pasted::read(&request.input)?;
    let project = &request.project;
    let sample = Sample {
        prompt: pasted.prompt,
        engine: pasted.engine,
        method: Method::Import,
        answer: pasted.answer,
        brand: pasted.brand,
        comparison: pasted.comparison,
        citations: pasted.citations,
        model: pasted.model,
        observed_at: pasted.observed_at,
        locale: project_locale(Some(&project.market), Some(&project.language)),
        ..Sample::default()
    };
    analyze_answer(&project.domain, &sample)
}

#[async_trait]
impl ResearchProvider for AnswerImport {
    async fn plan(&self, _: &Call, request: RunRequest) -> Answer<Plan> {
        offered(&request)?;
        Pasted::check(&request.input)?;
        Ok(Plan::FREE)
    }

    async fn run(&self, _: &Call, request: RunRequest) -> Answer<RunResult> {
        read(&request).map_err(log_only)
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
