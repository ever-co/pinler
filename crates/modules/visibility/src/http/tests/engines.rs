// SPDX-License-Identifier: Apache-2.0
//! Markets and engines: the default place, the choice of engines, and what it costs a month.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_answer_engine_api::{
    AnswerEngine, Asked, Collected, Question, QuestionPlan, Routes, Ticket,
};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::name::{PartId, PluginId};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::TenantTxn;
use ever_pinler_module_api::{PartRefusal, PartView, Parts, Unavailable};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::{Manifest, Metering, Offer};
use ever_pinler_plugin_api::settings::{Choices, Field};
use ever_pinler_research_provider_api::{
    KeywordOverview, KeywordOverviewRequest, Plan, ResearchProvider, RunRequest, RunResult,
    ServedRun,
};
use serde_json::{Map, Value, json};

/// The plugin id the test host gives what a test offers.
const PLUGIN: &str = "offered-by-the-test";

/// An engine plugin that says its routes and is never asked.
pub(super) struct RoutesOnly(Routes);

impl RoutesOnly {
    pub(super) fn recorded() -> Self {
        let routes = serde_json::from_str(include_str!("../../../fixtures/engine-routes.json"));
        Self(routes.expect("the recorded routes"))
    }
}

fn not_asked() -> CallError {
    CallError::permanent("not_asked", "these tests ask no engine")
}

#[async_trait]
impl AnswerEngine for RoutesOnly {
    async fn routes(&self, _: &Call, _: Nothing) -> Answer<Routes> {
        Ok(self.0.clone())
    }

    async fn plan(&self, _: &Call, _: Question) -> Answer<QuestionPlan> {
        Err(not_asked())
    }

    async fn ask(&self, _: &Call, _: Question) -> Answer<Asked> {
        Err(not_asked())
    }

    async fn collect(&self, _: &Call, _: Ticket) -> Answer<Collected> {
        Err(not_asked())
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }
}

fn choice(route: &str, samples: u32) -> Value {
    json!({ "plugin": PLUGIN, "route": route, "samplesPerDay": samples })
}

fn reach(engines: &Value, route: &str) -> Vec<(String, bool)> {
    let engines = engines["engines"].as_array().cloned().unwrap_or_default();
    let found = engines
        .iter()
        .find(|one| one["route"] == route)
        .cloned()
        .unwrap_or_default();
    let markets = found["markets"].as_array().cloned().unwrap_or_default();
    let place = |one: &Value| {
        (
            one["country"].as_str().unwrap_or_default().to_owned(),
            one["defaultPlace"] == true,
        )
    };
    markets.iter().map(place).collect()
}

#[tokio::test]
async fn a_project_has_its_own_market_while_it_keeps_none() {
    let server = super::server().await;
    let owner = &server.owner;
    let us = json!([{ "country": "US", "language": "en", "isDefault": true }]);
    let (status, saved) = server.send(owner, Method::GET, "/markets", None).await;
    assert_eq!(
        (status, &saved["saved"], &saved["markets"]),
        (StatusCode::OK, &json!(true), &us)
    );
    let waiting = (server.host.jobs().len(), server.rebuilds().await.len());
    let none = json!({ "markets": [] });
    let (status, own) = server
        .send(owner, Method::PUT, "/markets", Some(none))
        .await;
    assert_eq!(
        (status, own),
        (StatusCode::OK, json!({ "saved": false, "markets": us }))
    );

    let markets = json!({ "markets": [
        { "country": "us", "language": "EN" },
        { "country": "DE", "language": "de", "isDefault": true },
    ] });
    let (status, saved) = server
        .send(owner, Method::PUT, "/markets", Some(markets))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let expected = json!([
        { "country": "DE", "language": "de", "isDefault": true },
        { "country": "US", "language": "en", "isDefault": false },
    ]);
    assert_eq!(
        (&saved["saved"], &saved["markets"]),
        (&json!(true), &expected)
    );
    assert_eq!(
        (server.host.jobs().len(), server.rebuilds().await.len()),
        waiting,
        "each prompt keeps the country it is asked from, so nothing is asked for the markets"
    );
    let wrong = json!({ "markets": [{ "country": "Germany", "language": "de" }] });
    let (status, refused) = server
        .send(owner, Method::PUT, "/markets", Some(wrong))
        .await;
    assert_eq!(
        (status, refused["code"].as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, Some("invalid_markets"))
    );
}

#[tokio::test]
async fn an_engine_that_cannot_ask_from_germany_carries_the_default_place_mark() {
    let server = super::server().await;
    let owner = &server.owner;
    let markets = json!({ "markets": [{ "country": "DE", "language": "de" }, { "country": "US", "language": "en" }] });
    server
        .send(owner, Method::PUT, "/markets", Some(markets))
        .await;
    let (status, engines) = server.send(owner, Method::GET, "/engines", None).await;
    assert_eq!(status, StatusCode::OK, "{engines}");
    let germany_and_us = |germany, us| vec![("DE".to_owned(), germany), ("US".to_owned(), us)];
    assert_eq!(reach(&engines, "test-model"), germany_and_us(false, false));
    assert_eq!(reach(&engines, "test-search"), germany_and_us(true, false));
    assert_eq!(reach(&engines, "test-app"), germany_and_us(true, true));
    let offered = engines["engines"]
        .as_array()
        .expect("engines")
        .iter()
        .filter(|one| one["saved"] == false);
    let samples: Vec<&Value> = offered.map(|one| &one["samplesPerDay"]).collect();
    assert_eq!(
        samples,
        [&json!(3), &json!(3), &json!(1)],
        "3 for models, 1 for apps"
    );
}

#[tokio::test]
async fn the_projection_follows_the_formula_before_anything_is_saved() {
    let server = super::server().await;
    let owner = &server.owner;
    let one = json!({ "engines": [choice("test-model", 1)] });
    let (_, unread) = server
        .send(owner, Method::POST, "/engines/projection", Some(one))
        .await;
    assert_eq!(
        (&unread["judgeMicros"], &unread["monthlyMicros"]),
        (&json!(0), &json!(30 * 10_000)),
        "nobody chose a model that reads the answers"
    );
    server.judged_by_its_model().await;
    let three = json!({ "engines": [choice("test-model", 3), choice("test-search", 3), choice("test-app", 1)] });
    let (status, projection) = server
        .send(owner, Method::POST, "/engines/projection", Some(three))
        .await;
    assert_eq!(status, StatusCode::OK, "{projection}");
    // One prompt is on; the judge adds 0.1 cent; the search engine runs its schedule in the slow queue.
    let monthly = 3 * 30 * (10_000 + 1_000) + 3 * 30 * (8_000 + 1_000) + 30 * (30_000 + 1_000);
    assert_eq!(projection["monthlyMicros"], monthly);
    assert_eq!(projection["samplesPerMonth"], 3 * 30 + 3 * 30 + 30);
    assert_eq!(projection["runNowMicros"], 11_000 + 21_000 + 31_000);
    assert_eq!(projection["judgeMicros"], 1_000);
    let (_, engines) = server.send(owner, Method::GET, "/engines", None).await;
    assert_eq!(
        engines["projection"]["monthlyMicros"], 0,
        "nothing was saved"
    );
}

#[tokio::test]
async fn engines_are_saved_and_one_left_out_is_turned_off() {
    let server = super::server().await;
    server.judged_by_its_model().await;
    let owner = &server.owner;
    let both = json!({ "engines": [choice("test-model", 2), choice("test-app", 1)] });
    let (status, saved) = server
        .send(owner, Method::PUT, "/engines", Some(both))
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    let on: Vec<(&Value, &Value)> = saved["engines"]
        .as_array()
        .expect("engines")
        .iter()
        .map(|one| (&one["route"], &one["enabled"]))
        .collect();
    assert_eq!(
        on.len(),
        4,
        "the engine of the fixture, two saved and one offered"
    );
    let monthly = 2 * 30 * (10_000 + 1_000) + 30 * (30_000 + 1_000);
    assert_eq!(saved["projection"]["monthlyMicros"], monthly);

    let one = json!({ "engines": [choice("test-model", 2)] });
    let (_, after) = server.send(owner, Method::PUT, "/engines", Some(one)).await;
    let app = after["engines"]
        .as_array()
        .expect("engines")
        .iter()
        .find(|one| one["route"] == "test-app")
        .cloned();
    let app = app.expect("the app is still listed");
    assert_eq!(
        (&app["saved"], &app["enabled"]),
        (&json!(true), &json!(false))
    );

    let cases = [
        (
            json!({ "engines": [choice("no-such-engine", 1)] }),
            "unknown_engine",
        ),
        (
            json!({ "engines": [choice("test-model", 8)] }),
            "invalid_samples",
        ),
        (
            json!({ "engines": [choice("test-model", 0)] }),
            "invalid_samples",
        ),
        (
            json!({ "engines": [choice("test-model", 1), choice("test-model", 2)] }),
            "engine_twice",
        ),
    ];
    for (input, code) in cases {
        let (status, refused) = server
            .send(owner, Method::PUT, "/engines", Some(input))
            .await;
        assert_eq!(
            (status, refused["code"].as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, Some(code))
        );
    }
}

#[tokio::test]
async fn names_alone_cost_no_judge() {
    let server = super::server().await;
    let owner = &server.owner;
    let brand =
        json!({ "name": "Acme Booking", "website": "acme.example.com", "judgeMode": "names" });
    let (status, _) = server.send(owner, Method::PUT, "/brand", Some(brand)).await;
    assert_eq!(status, StatusCode::OK);
    let app = json!({ "engines": [choice("test-app", 1)] });
    let (_, projection) = server
        .send(owner, Method::POST, "/engines/projection", Some(app))
        .await;
    assert_eq!(
        (&projection["judgeMicros"], &projection["monthlyMicros"]),
        (&json!(0), &json!(30 * 30_000))
    );
}

/// A provider of answer surfaces through a supplier, planned per run and never run here.
struct Surfaces;

#[async_trait]
impl ResearchProvider for Surfaces {
    async fn plan(&self, _: &Call, _: RunRequest) -> Answer<Plan> {
        Ok(Plan::PER_RUN)
    }

    async fn run(&self, _: &Call, _: RunRequest) -> Answer<RunResult> {
        Err(not_asked())
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }

    async fn run_served(&self, _: &Call, _: ServedRun) -> Answer<RunResult> {
        Err(not_asked())
    }

    async fn keyword_overview(
        &self,
        _: &Call,
        _: KeywordOverviewRequest,
    ) -> Answer<KeywordOverview> {
        Err(not_asked())
    }
}

/// What the workspace runs: the provider, under the id the test host gives what a test offers.
struct Listed(Arc<Manifest>);

impl Listed {
    /// A provider saved as the supplier the adapter's table prices, offering answers of two surfaces.
    fn surfaces() -> Self {
        let surfaces = Choices::plain(&["google_ai_mode", "chatgpt"]);
        let offer = Offer::new("answers", "Observe one answer and its cited pages.")
            .fields(vec![
                Field::text("prompt", "Buyer question").required(),
                Field::select("engine", "Answer surface", surfaces),
                Field::text("country", "Two-letter country override"),
            ])
            .metering(Metering::PerRun);
        let id = PluginId::from_static("ever.research.surfaces");
        let mut manifest = Manifest::plugin(
            id,
            "Answer surfaces",
            "Reads answer surfaces.",
            Version::new(0, 1, 0),
        )
        .stored_as("searchapi")
        .offers::<dyn ResearchProvider>(vec![offer]);
        manifest.id = PartId::from_static(PLUGIN);
        Self(Arc::new(manifest))
    }
}

#[async_trait]
impl Parts for Listed {
    async fn list(&self, _: &TenantScope) -> Result<Vec<PartView>, Unavailable> {
        Ok(vec![PartView {
            manifest: self.0.clone(),
            on: true,
            lock: None,
            configured: true,
            settings: Map::new(),
            takes_account: true,
            account: None,
            more_accounts: Vec::new(),
            lacks: None,
            uses_operators_account: true,
        }])
    }

    async fn switch(&self, _: &TenantTxn, _: &PartId, _: bool) -> Result<(), PartRefusal> {
        Err(PartRefusal::Unknown)
    }

    async fn set(
        &self,
        _: &TenantTxn,
        _: &PartId,
        _: Map<String, Value>,
    ) -> Result<(), PartRefusal> {
        Err(PartRefusal::Unknown)
    }

    async fn save_account(
        &self,
        _: &TenantTxn,
        _: &PartId,
        _: BTreeMap<String, Option<Secret>>,
    ) -> Result<(), PartRefusal> {
        Err(PartRefusal::Unknown)
    }

    async fn remove_account(&self, _: &TenantTxn, _: &PartId) -> Result<(), PartRefusal> {
        Err(PartRefusal::Unknown)
    }
}

#[tokio::test]
async fn a_research_provider_that_returns_answers_offers_its_surfaces_as_apps() {
    let mut server = super::server().await;
    let host = server.host;
    server.host = host
        .offer::<dyn ResearchProvider>(Arc::new(Surfaces))
        .parts(Arc::new(Listed::surfaces()));
    let owner = &server.owner;
    let (status, engines) = server.send(owner, Method::GET, "/engines", None).await;
    assert_eq!(status, StatusCode::OK, "{engines}");
    let listed = engines["engines"].as_array().cloned().unwrap_or_default();
    let read: Vec<(String, String, String, u64)> = listed
        .iter()
        .filter(|one| one["kind"] == "app")
        .map(|one| {
            let text = |name: &str| one[name].as_str().unwrap_or_default().to_owned();
            let price = one["fastMicros"].as_u64().unwrap_or_default();
            (text("route"), text("title"), text("searches"), price)
        })
        .collect();
    let surface = |route: &str, title: &str| {
        (
            route.to_owned(),
            title.to_owned(),
            "hidden".to_owned(),
            4_000,
        )
    };
    let expected = vec![
        (
            "test-app".to_owned(),
            "Test app".to_owned(),
            "hidden".to_owned(),
            30_000,
        ),
        surface("google-ai-mode", "google_ai_mode through Answer surfaces"),
        surface("chatgpt", "chatgpt through Answer surfaces"),
    ];
    assert_eq!(
        read, expected,
        "one call of the supplier, as the adapter's table prices it"
    );
    let routes: Vec<&str> = listed
        .iter()
        .filter_map(|one| one["route"].as_str())
        .collect();
    for kept in ["test-model", "test-search"] {
        assert!(
            routes.contains(&kept),
            "the engine plugins stay: {routes:?}"
        );
    }
}
