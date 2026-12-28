// SPDX-License-Identifier: Apache-2.0
//! The search for suggested phrases as both of its suppliers answered the old code: the same request, once, and the
//! same result.
#![expect(
    clippy::expect_used,
    reason = "the helpers of a test stop it where it fails"
)]

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::client::log_only;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::HttpRequest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, not_offered};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use ever_pinler_research_provider_api::{
    KeywordOverview, KeywordOverviewRequest, Plan, ResearchProvider, RunRequest, RunResult,
    ServedRun,
};
use ever_pinler_supplier_evidence::testing::{
    OldCall, OldEnd, differences, old_calls, old_plans, plan_differences,
};
use ever_pinler_supplier_evidence::{TIMEOUT_MS, json_object, suggestions};
use serde_json::{Value, json};
use url::Url;

const RECORDING: &str = include_str!("../../../../tests/golden/extensions/old-autocomplete.json");

/// A supplier with nothing but this search.
#[derive(Clone, Copy)]
struct Supplier {
    address: &'static str,
    /// Whether the key is a parameter. Else it is a header.
    key_in_address: bool,
}

const SERPAPI: Supplier = Supplier {
    address: "https://serpapi.com/search.json",
    key_in_address: true,
};

const SEARCHAPI: Supplier = Supplier {
    address: "https://www.searchapi.io/api/v1/search",
    key_in_address: false,
};

impl Plugin for Supplier {
    fn manifest(&self) -> Manifest {
        let version = "0.1.0".parse().expect("a version");
        let id = PluginId::from_static("ever.research-suggestions");
        Manifest::plugin(id, "Suggestions", "Suggested phrases.", version)
            .offers::<dyn ResearchProvider>(vec![suggestions::offer()])
            .credentials(CredentialsSchema::new(vec![CredentialField::secret(
                "apiKey", "API key",
            )]))
    }

    fn register(&self, registrar: &mut Registrar) {
        let supplier = *self;
        registrar
            .provide::<dyn ResearchProvider>(move |host| Ok(Arc::new(Asked { supplier, host })));
    }
}

struct Asked {
    supplier: Supplier,
    host: HostHandle,
}

impl Asked {
    async fn collect(&self, request: &RunRequest) -> Answer<RunResult> {
        let query = suggestions::Query::read(request)?;
        let key = self.host.secret("apiKey")?.reveal();
        let mut url = Url::parse(self.supplier.address).expect("an address");
        url.query_pairs_mut().extend_pairs(query.parameters());
        if self.supplier.key_in_address {
            url.query_pairs_mut().append_pair("api_key", key);
        }
        let mut request = HttpRequest::get(url);
        if !self.supplier.key_in_address {
            request = request.header("authorization", format!("Bearer {key}"));
        }
        let http = self.host.http()?;
        let answer = json_object(http.as_ref(), "The supplier", request, TIMEOUT_MS).await?;
        query.result(&answer, 0)
    }
}

#[async_trait]
impl ResearchProvider for Asked {
    async fn plan(&self, _: &Call, request: RunRequest) -> Answer<Plan> {
        suggestions::plan(&request)
    }

    async fn run(&self, _: &Call, request: RunRequest) -> Answer<RunResult> {
        self.collect(&request).await.map_err(log_only)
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

fn runs(provider: &str) -> Vec<OldCall> {
    let calls = old_calls(&[RECORDING], provider);
    let ended = |wanted: fn(&OldEnd) -> bool| calls.iter().filter(|call| wanted(&call.end)).count();
    assert_eq!(ended(|end| matches!(end, OldEnd::Result(_))), 6);
    assert_eq!(ended(|end| matches!(end, OldEnd::Refused)), 2);
    assert_eq!(ended(|end| matches!(end, OldEnd::Failed(_))), 1);
    calls
}

#[tokio::test]
async fn serpapi_answers_as_it_did() {
    assert_eq!(
        differences(&SERPAPI, &runs("serpapi")).await,
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn searchapi_answers_as_it_did() {
    assert_eq!(
        differences(&SEARCHAPI, &runs("searchapi")).await,
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn one_call_is_planned_as_it_was() {
    for provider in ["serpapi", "searchapi"] {
        let plans = old_plans(&[RECORDING], provider);
        assert_eq!(plans.len(), 1);
        assert_eq!(
            plan_differences(&SERPAPI, &plans).await,
            Vec::<String>::new()
        );
    }
}

/// The comparison itself: a key in the wrong place is a request the old code did not send, and its own is missing.
#[tokio::test]
async fn a_request_sent_another_way_is_a_difference() {
    let calls = runs("serpapi");
    let found = differences(&SEARCHAPI, calls.get(..1).expect("a call")).await;
    assert_eq!(found.len(), 3, "{found:#?}");
    assert!(
        found
            .iter()
            .any(|one| one.contains("the old code also sent"))
    );
    assert!(
        found
            .iter()
            .any(|one| one.contains("the old code did not send"))
    );
    assert!(found.iter().any(|one| one.contains("it ended with")));
}

/// The recorded end with one part of it changed, and what was changed.
fn planted(end: &OldEnd) -> Vec<(&'static str, OldEnd)> {
    let OldEnd::Result(result) = end else {
        let failed = OldEnd::Failed("Another sentence.".to_owned());
        let result = OldEnd::Result(json!({ "observations": [], "recommendations": [] }));
        let is_a_sentence = matches!(end, OldEnd::Failed(_));
        let sentence = is_a_sentence.then_some(("the sentence of a failure", failed));
        return sentence
            .into_iter()
            .chain([("a result for a failure", result)])
            .collect();
    };
    let changed = |what, member: &str, value: Value| {
        let mut result = result.clone();
        *result.pointer_mut(member).expect("a part of the result") = value;
        (what, OldEnd::Result(result))
    };
    let mut paid = result.clone();
    paid["cost"] = json!({ "currency": "USD", "amount": 0.01 });
    vec![
        changed("a value", "/observations/0/value", json!(1_000)),
        changed("a label", "/observations/0/label", json!("another label")),
        changed("a detail", "/observations/0/details", json!({})),
        changed(
            "the advice",
            "/recommendations",
            json!([{ "title": "Do more" }]),
        ),
        changed("every observation", "/observations", json!([])),
        ("a cost", OldEnd::Result(paid)),
        (
            "a failure for a result",
            OldEnd::Failed("A sentence.".to_owned()),
        ),
    ]
}

#[tokio::test]
async fn a_planted_difference_is_found() {
    for call in runs("serpapi") {
        for (what, end) in planted(&call.end) {
            let mut changed = call.clone();
            changed.end = end;
            let found = differences(&SERPAPI, &[changed]).await;
            assert_eq!(found.len(), 1, "{what} in {}: {found:#?}", call.name);
        }
    }
}
