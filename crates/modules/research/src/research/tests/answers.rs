// SPDX-License-Identifier: Apache-2.0
//! A made-up answer route, counted per call, and one that only imports an answer somebody has. They call nobody.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::{Manifest, Metering, Offer};
use ever_pinler_plugin_api::settings::Field;
use ever_pinler_research_api::ANSWERS;
use ever_pinler_research_provider_api::{
    KeywordOverview, KeywordOverviewRequest, Plan, ResearchProvider, RunRequest, RunResult,
    ServedRun,
};

/// The id saved runs name the imports by.
pub(super) const IMPORTS: &str = "made-up-imports";

pub(super) struct MadeUpAnswers;

/// The offers of the two routes, whose questions are texts.
fn answers() -> Offer {
    Offer::new(ANSWERS, "Ask a buyer question.")
        .fields(vec![Field::text("prompt", "Buyer question").required()])
}

fn route(id: PluginId, saved: &'static str, offer: Offer) -> Manifest {
    Manifest::plugin(
        id,
        "Made-up answers",
        "Answers for tests.",
        Version::new(0, 1, 0),
    )
    .stored_as(saved)
    .offers::<dyn ResearchProvider>(vec![offer])
}

impl MadeUpAnswers {
    pub(super) fn manifest() -> Manifest {
        let id = PluginId::from_static("example.made-up-answers");
        route(id, "made-up-answers", answers().metering(Metering::PerCall))
    }
}

pub(super) struct OnlyImports;

impl OnlyImports {
    pub(super) fn manifest() -> Manifest {
        let answer = Field::text("answer", "Captured answer");
        let offer = answers().fields(vec![answer]).sample_fields(&["answer"]);
        route(
            PluginId::from_static("example.made-up-imports"),
            IMPORTS,
            offer,
        )
    }
}

fn never<T>() -> Answer<T> {
    Err(CallError::permanent(
        "not_asked",
        "no test runs a question here",
    ))
}

#[async_trait]
impl ResearchProvider for MadeUpAnswers {
    async fn plan(&self, _: &Call, _: RunRequest) -> Answer<Plan> {
        Ok(Plan::per_call(1))
    }

    async fn run(&self, _: &Call, _: RunRequest) -> Answer<RunResult> {
        never()
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }

    async fn run_served(&self, _: &Call, _: ServedRun) -> Answer<RunResult> {
        never()
    }

    async fn keyword_overview(
        &self,
        _: &Call,
        _: KeywordOverviewRequest,
    ) -> Answer<KeywordOverview> {
        never()
    }
}
