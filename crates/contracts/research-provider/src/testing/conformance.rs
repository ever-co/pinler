// SPDX-License-Identifier: Apache-2.0
//! What every research provider holds to.
//!
//! ```ignore
//! #[tokio::test]
//! async fn it_keeps_the_rules_of_a_provider() {
//!     conformance::provider(&SerpBench::new()).await;
//! }
//! ```

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Call, Failure, Nothing};
use ever_pinler_plugin_api::client::{LARGEST_RESULT, within_size};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::testing::forms::{Form, both_forms};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::Map;

use crate::{
    KeywordOverviewRequest, Plan, Project, ProviderClient, ResearchProvider, RunRequest, RunResult,
};

/// What a run of a case gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ran {
    /// This result.
    Result(RunResult),
    /// An error of this kind, for the log only.
    Fails(Failure),
    /// An error of this kind that tells a person this, from a free offer of a provider that takes no account.
    Tells(Failure, String),
}

/// One request a provider must answer as its old version did.
#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    /// What it shows, for the message of a failure.
    pub name: String,
    /// The request.
    pub request: RunRequest,
    /// What the plan answers, or the sentence a person reads when it refuses the input.
    pub plan: Result<Plan, String>,
    /// What the run gives, for a case whose plan holds.
    pub run: Option<Ran>,
}

impl Case {
    /// A case for this offer with these values of its form.
    #[must_use]
    pub fn new(name: &str, operation: &str, input: serde_json::Value) -> Self {
        let input: Map<String, serde_json::Value> =
            serde_json::from_value(input).expect("the values of a form");
        Self {
            name: name.to_owned(),
            request: RunRequest {
                operation: operation.to_owned(),
                input,
                project: sample_project(),
            },
            plan: Ok(Plan::FREE),
            run: None,
        }
    }

    /// Its plan.
    #[must_use]
    pub fn plans(mut self, plan: Plan) -> Self {
        self.plan = Ok(plan);
        self
    }

    /// Its plan refuses the input with this sentence, and nothing runs.
    #[must_use]
    pub fn refuses(mut self, sentence: &str) -> Self {
        self.plan = Err(sentence.to_owned());
        self.run = None;
        self
    }

    /// Its run gives this.
    #[must_use]
    pub fn runs(mut self, ran: Ran) -> Self {
        self.run = Some(ran);
        self
    }
}

/// The project every case runs for.
#[must_use]
pub fn sample_project() -> Project {
    Project {
        domain: "salon.example.com".to_owned(),
        market: "GB".to_owned(),
        language: "en".to_owned(),
    }
}

/// What the suite needs of the provider it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The provider under test, with made-up settings, its supplier played by the bench.
    fn provider(&self) -> Arc<dyn ResearchProvider>;

    /// Its manifest.
    fn manifest(&self) -> Manifest;

    /// The cases it answers. Together they hold every offer of the manifest.
    fn cases(&self) -> Vec<Case>;

    /// Makes the supplier ready for one case. A provider that calls nobody needs nothing.
    async fn before(&self, case: &Case) {
        let _ = case;
    }
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

/// Runs the whole suite against one provider, in both forms.
pub async fn provider(bench: &dyn Bench) {
    let manifest = bench.manifest();
    every_offer_has_a_case(bench, &manifest);
    for (form, provider) in both_forms::<dyn ResearchProvider>(bench.provider()) {
        let client = ProviderClient::new(Arc::clone(&provider), &manifest);
        for case in bench.cases() {
            bench.before(&case).await;
            it_plans_the_case(&client, &*provider, &case, form).await;
            it_runs_the_case(&client, &*provider, &case, form).await;
        }
        it_knows_its_offers_by_their_own_names(&*provider, form).await;
        it_leaves_configured_to_the_host_unless_it_says_otherwise(&*provider, &manifest, form)
            .await;
        it_refuses_an_overview_of_no_keyword(&*provider, form).await;
    }
}

fn every_offer_has_a_case(bench: &dyn Bench, manifest: &Manifest) {
    let cases = bench.cases();
    let named = |key: &str| cases.iter().any(|case| case.request.operation == key);
    let offers = manifest
        .provides
        .iter()
        .flat_map(|provided| provided.offers.iter());
    for offer in offers {
        assert!(named(&offer.key), "no case for the offer {}", offer.key);
    }
}

async fn it_plans_the_case(
    client: &ProviderClient,
    provider: &dyn ResearchProvider,
    case: &Case,
    form: Form,
) {
    let name = &case.name;
    let planned = client.plan(&call(), case.request.clone()).await;
    match &case.plan {
        Ok(plan) => {
            let planned = planned
                .unwrap_or_else(|error| panic!("{form:?} {name}: the plan failed: {error:?}"));
            assert_eq!(&planned, plan, "{form:?} {name}");
        }
        Err(sentence) => {
            let refused = planned.expect_err("a refusal");
            assert_eq!(
                refused.kind,
                Failure::Permanent,
                "{form:?} {name}: a refused input is permanent"
            );
            assert_eq!(refused.person.as_ref(), Some(sentence), "{form:?} {name}");
        }
    }
    let first = provider.plan(&call(), case.request.clone()).await;
    let again = provider.plan(&call(), case.request.clone()).await;
    assert_eq!(
        first, again,
        "{form:?} {name}: a plan calls nobody and answers the same each time"
    );
}

async fn it_runs_the_case(
    client: &ProviderClient,
    provider: &dyn ResearchProvider,
    case: &Case,
    form: Form,
) {
    let Some(expected) = &case.run else {
        return;
    };
    let name = &case.name;
    let ran = provider.run(&call(), case.request.clone()).await;
    match (ran, expected) {
        (Ok(result), Ran::Result(wanted)) => {
            assert!(
                result.evidence_holds(),
                "{form:?} {name}: evidence it does not have"
            );
            assert!(
                within_size(&result, LARGEST_RESULT).is_ok(),
                "{form:?} {name}: too large"
            );
            assert_eq!(&result, wanted, "{form:?} {name}");
        }
        (Err(error), Ran::Fails(kind)) => {
            assert_eq!(&error.kind, kind, "{form:?} {name}: {error:?}");
            assert_eq!(
                error.person, None,
                "{form:?} {name}: a run error is for the log only"
            );
        }
        (Err(error), Ran::Tells(kind, sentence)) => {
            assert!(
                client.may_tell_why(&case.request.operation),
                "{form:?} {name}: a run error of a paid offer or of an account is for the log only"
            );
            assert_eq!(&error.kind, kind, "{form:?} {name}: {error:?}");
            assert_eq!(error.person.as_ref(), Some(sentence), "{form:?} {name}");
        }
        (ran, _) => panic!("{form:?} {name}: expected {expected:?}, it gave {ran:?}"),
    }
}

async fn it_knows_its_offers_by_their_own_names(provider: &dyn ResearchProvider, form: Form) {
    for name in ["constructor", "__proto__", "toString"] {
        let request = RunRequest {
            operation: name.to_owned(),
            input: Map::new(),
            project: sample_project(),
        };
        let planned = provider.plan(&call(), request.clone()).await;
        let refused = planned.expect_err("no such offer");
        assert_eq!(refused.kind, Failure::Permanent, "{form:?}: plan of {name}");
        let ran = provider.run(&call(), request).await;
        let refused = ran.expect_err("no such offer");
        assert_eq!(refused.kind, Failure::Permanent, "{form:?}: run of {name}");
    }
}

async fn it_leaves_configured_to_the_host_unless_it_says_otherwise(
    provider: &dyn ResearchProvider,
    manifest: &Manifest,
    form: Form,
) {
    let answer = provider.configured(&call(), Nothing {}).await;
    let configured = answer.expect("an answer without calling anybody");
    if !manifest.answers_configured {
        assert!(
            configured,
            "{form:?}: the host decides from the credentials alone"
        );
    }
}

/// A caller looks this way whether the overview is there at all.
async fn it_refuses_an_overview_of_no_keyword(provider: &dyn ResearchProvider, form: Form) {
    let nothing = KeywordOverviewRequest {
        keywords: Vec::new(),
        market: "GB".to_owned(),
        language: "en".to_owned(),
    };
    let refused = provider.keyword_overview(&call(), nothing).await;
    let refused = refused.expect_err("an overview of no keyword");
    let codes = ["invalid_input", "not_offered"];
    assert!(
        codes.contains(&&*refused.code),
        "{form:?}: it neither refuses the input nor says that it has no overview: {refused:?}"
    );
}
