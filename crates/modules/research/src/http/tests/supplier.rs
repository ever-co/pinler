// SPDX-License-Identifier: Apache-2.0
//! A made-up supplier for the tests of runs. Its measure is counted per call and answers with advice and a cost; its
//! page reading is free, takes a saved page, refuses what is no web address without a sentence for a person, fails for
//! one address with words that stay in the log, and tells a person why it fails for another. It finds keywords for free,
//! and measures the rank of one on a device. It calls nobody.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::{Manifest, Metering, Offer};
use ever_pinler_plugin_api::settings::{Choices, Field};
use ever_pinler_research_provider_api::{
    Cost, KeywordOverview, KeywordOverviewRequest, Observation, Observed, Plan, Priority,
    Recommendation, ResearchProvider, RunRequest, RunResult, ServedRun,
};
use serde_json::{Map, Value, json};

/// The id saved runs name the supplier by.
pub(crate) const SUPPLIER: &str = "made-up-serp";
/// The address the supplier fails for.
pub(crate) const BROKEN: &str = "https://broken.example.com/";
/// The address of a site that never answers.
pub(crate) const SILENT: &str = "https://silent.example.com/";
/// What the supplier tells a person about that site.
pub(crate) const NO_ANSWER: &str = "The page could not be read. The site did not answer in time.";

pub(crate) struct MadeUpSerp;

impl MadeUpSerp {
    pub(crate) fn manifest() -> Manifest {
        let measure = Offer::new("measure", "Measure supplied samples.")
            .metering(Metering::PerCall)
            .fields(vec![
                Field::whole("samples", "Number of samples").required(),
                Field::text("term", "Research term").required(),
            ]);
        let page = Offer::new("read-page", "Read one page.")
            .fields(vec![
                Field::text("url", "Page address").required(),
                Field::text("html", "Saved page"),
                Field::whole("maxPages", "Pages"),
            ])
            .sample_fields(&["html"]);
        let keywords = Offer::new("find-keywords", "Find keywords.").fields(vec![
            Field::text("term", "Research term").required(),
            Field::whole("locationCode", "Location"),
        ]);
        let rank = Offer::new("rank", "Measure the rank of a keyword.")
            .metering(Metering::PerCall)
            .fields(vec![
                Field::text("keyword", "Keyword").required(),
                Field::text("country", "Country"),
                Field::whole("locationCode", "Location"),
                Field::select("device", "Device", Choices::plain(&["desktop", "mobile"]))
                    .required(),
            ]);
        Manifest::plugin(
            PluginId::from_static("example.made-up-serp"),
            "Made-up search results",
            "Answers made-up search results for tests.",
            Version::new(0, 1, 0),
        )
        .stored_as(SUPPLIER)
        .offers::<dyn ResearchProvider>(vec![measure, page, keywords, rank])
    }
}

fn samples(input: &Map<String, Value>) -> Option<u64> {
    let samples = input.get("samples").and_then(Value::as_u64);
    samples.filter(|count| (1..=5).contains(count))
}

fn text<'a>(input: &'a Map<String, Value>, name: &str) -> &'a str {
    input.get(name).and_then(Value::as_str).unwrap_or_default()
}

fn observation(kind: &str, label: &str, value: Option<Observed>) -> Observation {
    Observation {
        kind: kind.to_owned(),
        label: label.to_owned(),
        value,
        url: None,
        details: None,
    }
}

/// What the keyword finder answers: a keyword found in Great Britain, one with spaces around it, a measurement, and one
/// in another language.
fn keywords() -> RunResult {
    let mut abroad = observation("keyword", "espresso beans", None);
    abroad.details = json!({ "country": "gb" }).as_object().cloned();
    let padded = observation("keyword-suggestion", " flat white ", None);
    let measured = observation("local-measurement", "espresso", None);
    let mut french = observation("keyword", "grains de café", None);
    french.details = json!({ "language": "fr" }).as_object().cloned();
    RunResult {
        observations: vec![abroad, padded, measured, french],
        recommendations: Vec::new(),
        cost: None,
    }
}

fn measured(input: &Map<String, Value>) -> RunResult {
    let count = samples(input).unwrap_or_default();
    let measured = observation(
        "local-measurement",
        text(input, "term"),
        Some(Observed::Number(count.into())),
    );
    let mut ranked = observation("rank", "Harbor Cafe", Some(Observed::Number(4.into())));
    ranked.url = Some("https://harbor-cafe.example.com/menu".to_owned());
    ranked.details = json!({ "state": "found" }).as_object().cloned();
    RunResult {
        observations: vec![measured, ranked],
        recommendations: vec![
            Recommendation {
                priority: Some(Priority::High),
                title: "Add the opening hours".to_owned(),
                reason: "The menu page ranks without them.".to_owned(),
                evidence: vec![1],
            },
            Recommendation {
                priority: None,
                title: "Name the roast".to_owned(),
                reason: "The term is searched with it.".to_owned(),
                evidence: vec![0, 1],
            },
        ],
        cost: serde_json::from_value::<Cost>(json!({ "amount": 0.012, "currency": "USD" })).ok(),
    }
}

#[async_trait]
impl ResearchProvider for MadeUpSerp {
    async fn plan(&self, _: &Call, request: RunRequest) -> Answer<Plan> {
        match request.operation.as_str() {
            "read-page" if !text(&request.input, "url").starts_with("https://") => Err(
                CallError::permanent("invalid_input", "the address is no web address"),
            ),
            "read-page" | "find-keywords" => Ok(Plan::FREE),
            "rank" => Ok(Plan::per_call(1)),
            "measure" => {
                let refused = CallError::permanent("invalid_input", "samples out of range");
                let count = samples(&request.input);
                count
                    .map(Plan::per_call)
                    .ok_or_else(|| refused.person("Enter one to five samples."))
            }
            _ => Err(CallError::permanent("unknown_operation", "no such offer")),
        }
    }

    async fn run(&self, _: &Call, request: RunRequest) -> Answer<RunResult> {
        match request.operation.as_str() {
            "measure" => Ok(measured(&request.input)),
            "read-page" if text(&request.input, "url") == BROKEN => Err(CallError::permanent(
                "run_failed",
                "the made-up supplier said token=made-up-secret",
            )),
            "read-page" if text(&request.input, "url") == SILENT => {
                let failed = CallError::permanent("run_failed", "waited with token=made-up-secret");
                Err(failed.person(NO_ANSWER))
            }
            "find-keywords" => Ok(keywords()),
            "read-page" => Ok(RunResult {
                observations: vec![observation("page", text(&request.input, "url"), None)],
                recommendations: Vec::new(),
                cost: None,
            }),
            _ => Err(CallError::permanent("unknown_operation", "no such offer")),
        }
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }

    async fn run_served(&self, _: &Call, _: ServedRun) -> Answer<RunResult> {
        Err(ever_pinler_plugin_api::plugin::not_offered("run-served"))
    }

    async fn keyword_overview(
        &self,
        _: &Call,
        _: KeywordOverviewRequest,
    ) -> Answer<KeywordOverview> {
        Err(ever_pinler_plugin_api::plugin::not_offered(
            "keyword-overview",
        ))
    }
}
