// SPDX-License-Identifier: Apache-2.0
//! Each gateway keeps the rules of a research provider, is asked once, and stands where the operator says.
#![expect(
    clippy::expect_used,
    reason = "the helpers of a test stop it where it fails"
)]

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Failure, Nothing};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Plugin;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_research_prism::{KEY_FIELD, PrismGateway};
use ever_pinler_research_provider_api::old_shape::old_provider;
use ever_pinler_research_provider_api::testing::conformance::{self, Bench, Case, Ran};
use ever_pinler_research_provider_api::{Plan, ResearchProvider, RunResult};
use ever_pinler_supplier_evidence::testing::{old_listing, provider_with};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::{Map, Value, json};

const PAGES: &str = include_str!("pages.json");

struct PrismBench {
    gateway: PrismGateway,
    /// What the operator says about the place of each gateway.
    settings: Map<String, Value>,
    supplier: Arc<Recorded>,
}

fn origins(places: &str, forums: &str) -> Map<String, Value> {
    let origins = [
        ("PRISM_PLACES_API_ORIGIN", places),
        ("PRISM_FORUMS_API_ORIGIN", forums),
    ];
    let set = origins.iter().filter(|(_, origin)| !origin.is_empty());
    set.map(|(name, origin)| ((*name).to_owned(), (*origin).into()))
        .collect()
}

impl PrismBench {
    fn new(gateway: PrismGateway) -> Self {
        let places = "https://places.supplier.example";
        Self {
            gateway,
            settings: origins(places, "https://forums.supplier.example"),
            supplier: Arc::new(Recorded::from_files(&[PAGES])),
        }
    }

    fn standing(gateway: PrismGateway, settings: Map<String, Value>) -> Self {
        Self {
            settings,
            ..Self::new(gateway)
        }
    }

    /// A page about `query`, near a town where the gateway needs one.
    fn asking(&self, name: &str, query: &str) -> Case {
        match self.gateway {
            PrismGateway::Places => {
                Case::new(name, "places", json!({ "query": query, "near": "Lyon" }))
            }
            PrismGateway::Forums => Case::new(name, "discussions", json!({ "query": query })),
        }
    }

    async fn run(&self, query: &str) -> Answer<RunResult> {
        let [workspace, _] = two_workspaces();
        self.provider()
            .run(&call_in(&workspace), self.asking(query, query).request)
            .await
    }

    async fn is_configured(&self) -> bool {
        let [workspace, _] = two_workspaces();
        let (provider, call) = (self.provider(), call_in(&workspace));
        let configured = provider.configured(&call, Nothing {}).await;
        configured.expect("an answer")
    }
}

#[async_trait]
impl Bench for PrismBench {
    fn provider(&self) -> Arc<dyn ResearchProvider> {
        let account = BTreeMap::from([(KEY_FIELD.to_owned(), "made-up-key".to_owned())]);
        let supplier = Arc::clone(&self.supplier);
        provider_with(&self.gateway, &account, &self.settings, supplier).expect("a provider")
    }

    fn manifest(&self) -> Manifest {
        self.gateway.manifest()
    }

    fn cases(&self) -> Vec<Case> {
        let failing = |name: &str, query: &str, kind| {
            self.asking(name, query)
                .plans(Plan::per_call(1))
                .runs(Ran::Fails(kind))
        };
        let label = match self.gateway {
            PrismGateway::Places => "Business or category",
            PrismGateway::Forums => "Topic or buyer question",
        };
        let long = format!("{label}: use at most 500 characters.");
        let mut cases = vec![
            self.asking("a page", "salon").plans(Plan::per_call(1)),
            failing("no account", "no account", Failure::Halt),
            failing("a broken connection", "a broken line", Failure::Permanent),
            self.asking("no query", " ")
                .refuses(&format!("{label}: enter a value.")),
            self.asking("a long query", &"a".repeat(501)).refuses(&long),
        ];
        if self.gateway == PrismGateway::Places {
            let nowhere = json!({ "query": "salon", "limit": 21 });
            cases.push(Case::new("no place", "places", nowhere).refuses(
                "City or area: enter a text. Results per request (1–20): enter 20 or less.",
            ));
        }
        cases
    }
}

#[tokio::test]
async fn each_keeps_the_rules_of_a_provider() {
    for gateway in PrismGateway::ALL {
        conformance::provider(&PrismBench::new(gateway)).await;
    }
}

/// Down to the labels.
#[test]
fn each_offers_what_the_old_provider_offered() {
    let registries = include_str!("../../../../tests/golden/extensions/registries.json");
    for gateway in PrismGateway::ALL {
        let manifest = gateway.manifest();
        let listed = old_provider(&manifest, false, &|_| Vec::new());
        assert_eq!(listed, old_listing(registries, manifest.saved_id()));
    }
}

/// The page holds no more rows than were asked for, and says that there were more.
#[tokio::test]
async fn a_page_holds_what_was_asked_for() {
    let result = PrismBench::new(PrismGateway::Places).run("salon").await;
    let rows = serde_json::to_value(result.expect("a page").observations).expect("JSON");
    assert_eq!(rows.as_array().map(Vec::len), Some(3));
    let expected = json!({
        "method": "places", "near": "Lyon", "requestedLimit": 2, "returned": 3, "unusable": 0, "reportedCount": 3,
        "moreAvailable": null, "coverage": "partial", "supplierRequests": 1,
    });
    assert_eq!(rows[0]["details"], expected);
    assert_eq!(rows[1]["url"], "https://www.salon.example.com/visit");
    assert_eq!(rows[1]["details"]["projectWebsite"], true);
    assert_eq!(rows[2]["details"]["projectWebsite"], false);
    assert_eq!(rows[2]["details"]["resultOrder"], 2);
}

#[tokio::test]
async fn businesses_for_a_project_without_a_host_are_not_asked_for() {
    let bench = PrismBench::new(PrismGateway::Places);
    let [workspace, _] = two_workspaces();
    let mut request = bench.asking("a page", "salon").request;
    "https://".clone_into(&mut request.project.domain);
    let answer = bench.provider().run(&call_in(&workspace), request).await;
    assert_eq!(answer.expect_err("a refusal").code, "invalid_project");
    assert_eq!(bench.supplier.asked().len(), 0);
}

#[tokio::test]
async fn a_lost_answer_sends_nothing_again() {
    for gateway in PrismGateway::ALL {
        let bench = PrismBench::new(gateway);
        let error = bench.run("a broken line").await.expect_err("a failure");
        assert_eq!(error.code, "outcome_unknown", "{gateway:?}");
        assert_eq!(bench.supplier.asked().len(), 1, "{gateway:?}");
    }
}

/// A key goes to an address the operator named and nowhere else, and an address that cannot be a gateway counts as
/// none.
#[tokio::test]
async fn a_gateway_without_a_sound_address_is_never_asked() {
    let places = PrismGateway::Places;
    assert!(PrismBench::new(places).is_configured().await);
    for refused in [
        "",
        "http://places.supplier.example",
        "https://user@places.supplier.example",
        "https://places.supplier.example:8443",
        "https://places.supplier.example/path",
        "https://127.0.0.1",
        "https://[::1]",
        "https://localhost",
        "https://gateway.local",
    ] {
        let set = origins(refused, "https://forums.supplier.example");
        let bench = PrismBench::standing(places, set);
        assert!(!bench.is_configured().await, "{refused}");
        let error = bench.run("salon").await.expect_err("a refusal");
        let sentence = "Configure the provisioned HTTPS gateway origin on the server.";
        assert_eq!((error.kind, error.log.as_str()), (Failure::Halt, sentence));
        assert_eq!(bench.supplier.asked().len(), 0, "{refused}");
    }
    let forums = origins("https://places.supplier.example", "");
    let forums = PrismBench::standing(PrismGateway::Forums, forums);
    assert!(
        !forums.is_configured().await,
        "each has an address of its own"
    );
}
