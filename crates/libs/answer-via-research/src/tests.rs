// SPDX-License-Identifier: Apache-2.0
//! The routes, prices and answers of a provider that returns answers, over a provider that plays its supplier.

use std::sync::{Arc, Mutex};

use ever_pinler_answer_engine_api::{Link, Searches, SearchesOffer};
use ever_pinler_core::contract::Failure;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Metering;
use ever_pinler_plugin_api::settings::Field;
use ever_pinler_research_provider_api::{
    KeywordOverview, KeywordOverviewRequest, Plan, RunResult, ServedRun,
};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::json;

use super::*;

/// A provider of two Google surfaces, where an overview takes a second call, as the old supplier's did.
#[derive(Default)]
struct Surfaces {
    asked: Mutex<Vec<RunRequest>>,
}

#[async_trait]
impl ResearchProvider for Surfaces {
    async fn plan(&self, _: &Call, request: RunRequest) -> Answer<Plan> {
        let surface = request.input.get("engine").and_then(Value::as_str);
        let calls = if surface == Some("google_ai_overview") {
            2
        } else {
            1
        };
        Ok(Plan::per_call(calls))
    }

    async fn run(&self, _: &Call, request: RunRequest) -> Answer<RunResult> {
        self.asked.lock().expect("the requests").push(request);
        let result = json!({
            "observations": [
                { "kind": "answer", "label": "Best salon app?", "value": "Try **Acme**.", "details": { "model": " surface model " } },
                { "kind": "mention", "label": "acme.example.com", "value": 1 },
                { "kind": "citation", "label": "Acme guide", "value": "A quote.", "url": "https://acme.example.com/guide" },
                { "kind": "citation", "label": "", "value": "https://rival.example.org/" },
                { "kind": "citation", "label": "A file", "value": "ftp://files.example.org/list" },
            ],
            "recommendations": [],
            "cost": { "amount": 0.015, "currency": "USD" },
        });
        Ok(serde_json::from_value(result).expect("a result"))
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }

    async fn run_served(&self, _: &Call, _: ServedRun) -> Answer<RunResult> {
        Err(CallError::permanent("not_offered", "no served runs"))
    }

    async fn keyword_overview(
        &self,
        _: &Call,
        _: KeywordOverviewRequest,
    ) -> Answer<KeywordOverview> {
        Err(CallError::permanent("not_offered", "no keywords"))
    }
}

const TABLE: &[CallPrice] = &[CallPrice {
    provider: "google-surfaces",
    micros: 15_000,
    priced_on: "2026-12-21",
    plan: "made up for the test",
}];

fn answers_offer(with_country: bool) -> Offer {
    let surfaces = Choices::plain(&["google_ai_mode", "google_ai_overview", "Not A Key!"]);
    let mut fields = vec![
        Field::text("prompt", "Buyer question").required(),
        Field::select("engine", "Answer surface", surfaces),
    ];
    if with_country {
        fields.push(Field::text("country", "Two-letter country override"));
    }
    Offer::new(ANSWERS, "Observe one answer and its cited pages.")
        .fields(fields)
        .metering(Metering::PerCall)
}

fn manifest(offers: Vec<Offer>) -> Manifest {
    let id = PluginId::from_static("ever.research.google-surfaces");
    let summary = "Reads answer surfaces, for tests.";
    Manifest::plugin(id, "Surface reader", summary, Version::new(0, 1, 0))
        .stored_as("google-surfaces")
        .offers::<dyn ResearchProvider>(offers)
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn question(engine: &str, country: &str) -> Question {
    Question {
        engine: engine.to_owned(),
        prompt: "Best salon app?".to_owned(),
        market: Market::new(country, "en"),
        mode: Mode::Fast,
    }
}

#[tokio::test]
async fn each_surface_is_a_route_priced_by_its_planned_calls() {
    let provider = Arc::new(Surfaces::default());
    let manifest = manifest(vec![answers_offer(true)]);
    let engine = AnswerViaResearch::new(provider, &manifest, TABLE).expect("engines");
    let routes = engine.routes(&call(), Nothing {}).await.expect("routes");
    let read: Vec<(&str, &str, u64)> = routes
        .routes
        .iter()
        .map(|route| {
            (
                route.id.as_str(),
                route.title.as_str(),
                route.price.fast_micros,
            )
        })
        .collect();
    let expected = [
        (
            "google-ai-mode",
            "google_ai_mode through Surface reader",
            15_000,
        ),
        (
            "google-ai-overview",
            "google_ai_overview through Surface reader",
            30_000,
        ),
    ];
    assert_eq!(read, expected, "a value that makes no key is left out");
    let first = &routes.routes[0];
    assert_eq!(
        (
            first.kind,
            &first.places,
            first.searches,
            first.price.slow_micros
        ),
        (
            EngineKind::App,
            &Places::Anywhere,
            SearchesOffer::Hidden,
            None
        )
    );
    let planned = engine
        .plan(&call(), question("google-ai-overview", "GB"))
        .await;
    let planned = planned.expect("a plan");
    assert_eq!(
        (planned.price_micros, planned.default_place),
        (30_000, false)
    );
}

#[tokio::test]
async fn a_question_is_a_run_of_the_offer_and_its_answer_is_read_back() {
    let provider = Arc::new(Surfaces::default());
    let manifest = manifest(vec![answers_offer(true)]);
    let engine = AnswerViaResearch::new(provider.clone(), &manifest, TABLE).expect("engines");
    let asked = engine.ask(&call(), question("google-ai-mode", "GB")).await;
    let Ok(Asked::Answered { answer }) = asked else {
        panic!("an answer, not {asked:?}");
    };
    assert_eq!(answer.text, "Try **Acme**.");
    let links = [
        Link {
            url: "https://acme.example.com/guide".to_owned(),
            title: Some("Acme guide".to_owned()),
        },
        Link {
            url: "https://rival.example.org/".to_owned(),
            title: None,
        },
    ];
    assert_eq!(
        answer.links, links,
        "in order, without the address that is no web page"
    );
    assert_eq!(answer.model_version.as_deref(), Some("surface model"));
    assert_eq!(answer.reported_cost_micros, Some(15_000));
    assert_eq!(answer.searches, Searches::none(SearchesOffer::Hidden));
    let requests = provider.asked.lock().expect("the requests").clone();
    let input = json!({ "prompt": "Best salon app?", "engine": "google_ai_mode", "country": "GB" });
    assert_eq!(Value::Object(requests[0].input.clone()), input);
    let project = &requests[0].project;
    assert_eq!(
        (project.market.as_str(), project.language.as_str()),
        ("GB", "en")
    );
}

#[tokio::test]
async fn an_offer_without_a_country_asks_from_its_default_place() {
    let provider = Arc::new(Surfaces::default());
    let manifest = manifest(vec![answers_offer(false)]);
    let engine = AnswerViaResearch::new(provider.clone(), &manifest, TABLE).expect("engines");
    let planned = engine.plan(&call(), question("google-ai-mode", "DE")).await;
    assert!(planned.expect("a plan").default_place);
    let asked = engine.ask(&call(), question("google-ai-mode", "DE")).await;
    let Ok(Asked::Answered { answer }) = asked else {
        panic!("an answer, not {asked:?}");
    };
    assert!(answer.default_place);
    let requests = provider.asked.lock().expect("the requests").clone();
    assert_eq!(requests[0].input.get("country"), None);
}

#[tokio::test]
async fn a_slow_question_or_an_unknown_surface_is_refused_before_any_run() {
    let provider = Arc::new(Surfaces::default());
    let manifest = manifest(vec![answers_offer(true)]);
    let engine = AnswerViaResearch::new(provider.clone(), &manifest, TABLE).expect("engines");
    let mut slow = question("google-ai-mode", "GB");
    slow.mode = Mode::Slow;
    let refused = engine.plan(&call(), slow).await.expect_err("no slow mode");
    assert_eq!(refused.person.as_deref(), Some(NO_SLOW_MODE));
    let refused = engine
        .ask(&call(), question("chat", "GB"))
        .await
        .expect_err("no surface");
    assert_eq!(refused.kind, Failure::Permanent);
    assert!(provider.asked.lock().expect("the requests").is_empty());
}

#[test]
fn a_provider_serves_no_engine_without_answers_surfaces_or_a_price() {
    let provider: Arc<dyn ResearchProvider> = Arc::new(Surfaces::default());
    let other = Offer::new("keywords", "Suggest keywords.");
    let without_answers = manifest(vec![other]);
    assert!(AnswerViaResearch::new(provider.clone(), &without_answers, TABLE).is_none());
    let one_line = Offer::new(ANSWERS, "Observe one answer.")
        .fields(vec![Field::text("engine", "Answer surface")]);
    let without_surfaces = manifest(vec![one_line]);
    assert!(AnswerViaResearch::new(provider.clone(), &without_surfaces, TABLE).is_none());
    let unpriced = manifest(vec![answers_offer(true)]);
    assert!(AnswerViaResearch::new(provider, &unpriced, &[]).is_none());
}

#[test]
fn a_run_without_text_is_an_empty_answer_only_when_the_surface_said_so() {
    let empty: RunResult = serde_json::from_value(json!({
        "observations": [{ "kind": "answer-availability", "label": "Best salon app?", "value": null }],
        "recommendations": [],
    }))
    .expect("a result");
    let answer = answer_of(&empty, SearchesOffer::Hidden, false).expect("an empty answer");
    assert_eq!((answer.text.as_str(), answer.links.len()), ("", 0));
    let nothing = RunResult::default();
    let refused = answer_of(&nothing, SearchesOffer::Hidden, false).expect_err("no answer");
    assert_eq!((refused.kind, refused.person), (Failure::Permanent, None));
}

#[test]
fn a_cost_counts_only_in_us_dollars() {
    let cost = |amount: f64, currency: &str| ever_pinler_research_provider_api::Cost {
        amount: serde_json::Number::from_f64(amount).expect("a number"),
        currency: currency.to_owned(),
    };
    assert_eq!(micros_of(&cost(0.004, "USD")), Some(4_000));
    assert_eq!(micros_of(&cost(1.5, "usd")), Some(1_500_000));
    assert_eq!(micros_of(&cost(0.004, "EUR")), None);
    assert_eq!(micros_of(&cost(-1.0, "USD")), None);
    let priced: Vec<&str> = PRICES.iter().map(|price| price.provider).collect();
    assert_eq!(priced, ["searchapi", "serpapi"]);
}
