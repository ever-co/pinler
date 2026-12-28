// SPDX-License-Identifier: Apache-2.0
//! The suite passes a sound provider and fails each provider that breaks one of its rules.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::client::LARGEST_RESULT;
use ever_pinler_plugin_api::manifest::{Manifest, Metering, Offer};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema, Field};
use ever_pinler_research_provider_api::testing::conformance::{self, Bench, Case, Ran};
use ever_pinler_research_provider_api::{
    KeywordOverview, KeywordOverviewRequest, Observation, Observed, Plan, ProviderClient,
    Recommendation, ResearchProvider, RunRequest, RunResult, ServedRun,
};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::json;

/// The one rule a provider breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    CountOutOfRange,
    RefusalWithoutSentence,
    PlanChangesEachTime,
    RunDiffers,
    RunErrorForAPerson,
    EvidenceItDoesNotHave,
    TooLarge,
    KnowsConstructor,
    SaysNotConfigured,
    AnswersAnOverviewOfNothing,
}

struct Sample {
    fault: Fault,
    plans: AtomicU64,
}

fn samples(request: &RunRequest) -> Option<u64> {
    let samples = request
        .input
        .get("samples")
        .and_then(serde_json::Value::as_u64);
    samples.filter(|count| (1..=5).contains(count))
}

fn measured(request: &RunRequest) -> RunResult {
    let term = request
        .input
        .get("term")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    let count = samples(request).unwrap_or_default();
    RunResult {
        observations: vec![Observation {
            kind: "local-measurement".to_owned(),
            label: term.to_owned(),
            value: Some(Observed::Number(count.into())),
            url: None,
            details: None,
        }],
        recommendations: Vec::new(),
        cost: None,
    }
}

#[async_trait]
impl ResearchProvider for Sample {
    async fn plan(&self, _: &Call, request: RunRequest) -> Answer<Plan> {
        let known = request.operation == "measure" || request.operation == "rank";
        if !known && self.fault != Fault::KnowsConstructor {
            return Err(CallError::permanent("unknown_operation", "no such offer"));
        }
        if request.operation != "measure" {
            return Ok(Plan::FREE);
        }
        let planned = self.plans.fetch_add(1, Ordering::SeqCst);
        let Some(count) = samples(&request) else {
            let refused = CallError::permanent("invalid_input", "samples out of range");
            if self.fault == Fault::RefusalWithoutSentence {
                return Err(refused);
            }
            return Err(refused.person("Enter one to five samples."));
        };
        let count = match self.fault {
            Fault::CountOutOfRange => 0,
            Fault::PlanChangesEachTime => count + planned,
            _ => count,
        };
        Ok(Plan::per_call(count))
    }

    async fn run(&self, _: &Call, request: RunRequest) -> Answer<RunResult> {
        let known = request.operation == "measure" || request.operation == "rank";
        if !known && self.fault != Fault::KnowsConstructor {
            return Err(CallError::permanent("unknown_operation", "no such offer"));
        }
        if request.operation == "rank" {
            let failed = CallError::retry("supplier_busy", "the supplier said 503");
            if self.fault == Fault::RunErrorForAPerson {
                return Err(failed.person("Try again later."));
            }
            return Err(failed);
        }
        let mut result = measured(&request);
        if self.fault == Fault::RunDiffers {
            "something else".clone_into(&mut result.observations[0].label);
        }
        if self.fault == Fault::TooLarge {
            let largest = usize::try_from(LARGEST_RESULT).unwrap_or(usize::MAX);
            result.observations[0].label = "a".repeat(largest);
        }
        if self.fault == Fault::EvidenceItDoesNotHave {
            result.recommendations.push(Recommendation {
                priority: None,
                title: "Look".to_owned(),
                reason: "Here.".to_owned(),
                evidence: vec![7],
            });
        }
        Ok(result)
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(self.fault != Fault::SaysNotConfigured)
    }

    async fn run_served(&self, _: &Call, _: ServedRun) -> Answer<RunResult> {
        Err(ever_pinler_plugin_api::plugin::not_offered("run-served"))
    }

    async fn keyword_overview(
        &self,
        _: &Call,
        _: KeywordOverviewRequest,
    ) -> Answer<KeywordOverview> {
        if self.fault == Fault::AnswersAnOverviewOfNothing {
            return Ok(KeywordOverview {
                keywords: Vec::new(),
                cost: None,
            });
        }
        Err(ever_pinler_plugin_api::plugin::not_offered(
            "keyword-overview",
        ))
    }
}

struct SampleBench(Fault);

#[async_trait]
impl Bench for SampleBench {
    fn provider(&self) -> Arc<dyn ResearchProvider> {
        Arc::new(Sample {
            fault: self.0,
            plans: AtomicU64::new(0),
        })
    }

    fn manifest(&self) -> Manifest {
        let measure = Offer::new("measure", "Measure supplied samples.")
            .metering(Metering::PerCall)
            .fields(vec![
                Field::whole("samples", "Number of samples").required(),
                Field::text("term", "Research term").required(),
            ]);
        let rank = Offer::new("rank", "Read a test capture.")
            .fields(vec![Field::text("keyword", "Keyword").required()]);
        Manifest::plugin(
            PluginId::from_static("example.sample"),
            "Local measurement fixture",
            "Measures supplied samples.",
            Version::new(0, 1, 0),
        )
        .offers::<dyn ResearchProvider>(vec![measure, rank])
    }

    fn cases(&self) -> Vec<Case> {
        let two = json!({ "samples": 2, "term": "salons" });
        let six = json!({ "samples": 6, "term": "salons" });
        let blank = json!({ "samples": 2, "term": "" });
        let expected = measured(&RunRequest {
            operation: "measure".to_owned(),
            input: serde_json::from_value(two.clone()).unwrap_or_default(),
            project: conformance::sample_project(),
        });
        vec![
            Case::new("two samples", "measure", two)
                .plans(Plan::per_call(2))
                .runs(Ran::Result(expected)),
            Case::new("six samples", "measure", six).refuses("Enter one to five samples."),
            Case::new("no term", "measure", blank).refuses("Research term must be filled in."),
            Case::new("a busy supplier", "rank", json!({ "keyword": "salons" }))
                .runs(Ran::Fails(Failure::Retry)),
        ]
    }
}

/// The sample, whose free offer tells a person why it failed.
struct TellingBench {
    sample: SampleBench,
    takes_an_account: bool,
}

impl TellingBench {
    const fn new(takes_an_account: bool) -> Self {
        Self {
            sample: SampleBench(Fault::RunErrorForAPerson),
            takes_an_account,
        }
    }
}

#[async_trait]
impl Bench for TellingBench {
    fn provider(&self) -> Arc<dyn ResearchProvider> {
        self.sample.provider()
    }

    fn manifest(&self) -> Manifest {
        let manifest = self.sample.manifest();
        if !self.takes_an_account {
            return manifest;
        }
        let key = CredentialField::secret("apiKey", "API key");
        manifest.credentials(CredentialsSchema::new(vec![key]))
    }

    fn cases(&self) -> Vec<Case> {
        let mut cases = self.sample.cases();
        cases.retain(|case| case.request.operation == "measure");
        let told = Ran::Tells(Failure::Retry, "Try again later.".to_owned());
        let busy = Case::new("a busy supplier", "rank", json!({ "keyword": "salons" }));
        cases.push(busy.runs(told));
        cases
    }
}

async fn holds(bench: impl Bench + 'static) -> bool {
    let checked = tokio::spawn(async move { conformance::provider(&bench).await });
    checked.await.is_ok()
}

async fn passes(fault: Fault) -> bool {
    holds(SampleBench(fault)).await
}

#[tokio::test]
async fn only_a_free_offer_of_a_provider_without_an_account_tells_a_person_why_it_failed() {
    assert!(holds(TellingBench::new(false)).await);
    assert!(!holds(TellingBench::new(true)).await);
    let client = |takes_an_account| {
        let bench = TellingBench::new(takes_an_account);
        ProviderClient::new(bench.provider(), &bench.manifest())
    };
    let request = RunRequest {
        operation: "rank".to_owned(),
        input: serde_json::Map::new(),
        project: conformance::sample_project(),
    };
    let [workspace, _] = two_workspaces();
    for (takes_an_account, told) in [(false, Some("Try again later.")), (true, None)] {
        let client = client(takes_an_account);
        let call = call_in(&workspace);
        let ran = client.run(&call, request.clone(), true).await;
        let failed = ran.expect_err("a busy supplier");
        assert_eq!(failed.person.as_deref(), told);
    }
    assert!(client(false).may_tell_why("rank"));
    assert!(
        !client(false).may_tell_why("measure"),
        "somebody pays for it"
    );
    assert!(!client(false).may_tell_why("constructor"), "it is no offer");
}

#[tokio::test]
async fn a_sound_provider_passes() {
    assert!(passes(Fault::None).await);
}

#[tokio::test]
async fn each_broken_rule_fails_the_suite() {
    let faults = [
        Fault::CountOutOfRange,
        Fault::RefusalWithoutSentence,
        Fault::PlanChangesEachTime,
        Fault::RunDiffers,
        Fault::RunErrorForAPerson,
        Fault::EvidenceItDoesNotHave,
        Fault::TooLarge,
        Fault::KnowsConstructor,
        Fault::SaysNotConfigured,
        Fault::AnswersAnOverviewOfNothing,
    ];
    for fault in faults {
        assert!(!passes(fault).await, "{fault:?} passed");
    }
}

/// The sentences of the old list of providers, which people and agents know.
#[tokio::test]
async fn an_unknown_offer_and_a_missing_account_are_refused_in_the_old_words() {
    let bench = SampleBench(Fault::None);
    let client = ProviderClient::new(bench.provider(), &bench.manifest());
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    let known = bench.cases().remove(0).request;
    let unknown = RunRequest {
        operation: "constructor".to_owned(),
        ..known.clone()
    };
    let planned = client.plan(&call, unknown.clone()).await;
    let planned = planned.expect_err("no such offer");
    let said = planned.person.as_deref();
    assert_eq!(said, Some("Unknown research operation."));
    let ran = client.run(&call, unknown, true).await;
    let ran = ran.expect_err("no such offer");
    assert_eq!(ran.log, "Unsupported provider or operation.");
    let ran = client.run(&call, known, false).await;
    let ran = ran.expect_err("no account");
    assert_eq!(ran.kind, Failure::Halt);
    let needs = "The selected provider needs credentials for this deployment or tenant.";
    assert_eq!(ran.log, needs);
}
