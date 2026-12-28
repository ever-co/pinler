// SPDX-License-Identifier: Apache-2.0
//! Each service keeps the rules of a research provider, and is asked once.
#![expect(
    clippy::expect_used,
    reason = "the helpers of a test stop it where it fails"
)]

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Failure};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Plugin;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_research_answer_services::{AnswerService, KEY_FIELD, MODEL_FIELD};
use ever_pinler_research_provider_api::old_shape::old_provider;
use ever_pinler_research_provider_api::testing::conformance::{self, Bench, Case, Ran};
use ever_pinler_research_provider_api::{Plan, ResearchProvider, RunResult};
use ever_pinler_supplier_evidence::testing::{old_listing, provider_with};
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::{Map, Value, json};

const ANSWERS: &str = include_str!("answers.json");

struct ServiceBench {
    service: AnswerService,
    account: BTreeMap<String, String>,
    /// What the operator set for the whole installation.
    settings: Map<String, Value>,
    supplier: Arc<Recorded>,
}

impl ServiceBench {
    /// A service with an account that has everything it needs.
    fn new(service: AnswerService) -> Self {
        let fields = service.manifest().credentials.fields.into_iter();
        let filled = fields.map(|field| {
            let value = if field.secret {
                "made-up-key"
            } else {
                "grok-made-up"
            };
            (field.name, value.to_owned())
        });
        Self {
            service,
            account: filled.collect(),
            settings: Map::new(),
            supplier: Arc::new(Recorded::from_files(&[ANSWERS])),
        }
    }

    async fn ask(&self, prompt: &str) -> Answer<RunResult> {
        let [workspace, _] = two_workspaces();
        self.provider()
            .run(&call_in(&workspace), asking(prompt, prompt).request)
            .await
    }
}

fn asking(name: &str, prompt: &str) -> Case {
    Case::new(name, "answers", json!({ "prompt": prompt }))
}

#[async_trait]
impl Bench for ServiceBench {
    fn provider(&self) -> Arc<dyn ResearchProvider> {
        let supplier = Arc::clone(&self.supplier);
        provider_with(&self.service, &self.account, &self.settings, supplier).expect("a provider")
    }

    fn manifest(&self) -> Manifest {
        self.service.manifest()
    }

    fn cases(&self) -> Vec<Case> {
        let long = json!({ "prompt": "a".repeat(4001) });
        vec![
            asking("an answer", "Which salon?").plans(Plan::PER_RUN),
            asking("the longest question", &"a".repeat(4000)).plans(Plan::PER_RUN),
            asking("no account", "no account")
                .plans(Plan::PER_RUN)
                .runs(Ran::Fails(Failure::Halt)),
            asking("a broken connection", "a broken line")
                .plans(Plan::PER_RUN)
                .runs(Ran::Fails(Failure::Permanent)),
            asking("no answer", "nothing to say")
                .plans(Plan::PER_RUN)
                .runs(Ran::Fails(Failure::Permanent)),
            asking("no question", " ").refuses("Buyer question must be filled in."),
            Case::new("a number", "answers", json!({ "prompt": 7 }))
                .refuses("Buyer question: enter a text."),
            Case::new("a long question", "answers", long)
                .refuses("Buyer question: use at most 4000 characters."),
        ]
    }
}

#[tokio::test]
async fn each_keeps_the_rules_of_a_provider() {
    for service in AnswerService::ALL {
        conformance::provider(&ServiceBench::new(service)).await;
    }
}

/// Down to the labels. The model of Grok is not required any more, because the operator can name it for everybody.
#[test]
fn each_offers_what_the_old_provider_offered() {
    let registries = include_str!("../../../../tests/golden/extensions/registries.json");
    for service in AnswerService::ALL {
        let manifest = service.manifest();
        let listed = old_provider(&manifest, false, &|_| Vec::new());
        let mut old = old_listing(registries, manifest.saved_id());
        if service == AnswerService::Grok {
            let model = old["credentialFields"][1].as_object_mut();
            model.expect("a field").remove("required");
        }
        assert_eq!(listed, old);
    }
}

#[tokio::test]
async fn a_lost_answer_sends_nothing_again() {
    for service in AnswerService::ALL {
        let bench = ServiceBench::new(service);
        let error = bench.ask("a broken line").await.expect_err("a failure");
        assert_eq!(error.code, "outcome_unknown", "{service:?}");
        let asked = bench.supplier.asked();
        let times: Vec<u64> = asked.iter().map(|one| one.options.timeout_ms).collect();
        assert_eq!(times, [90_000], "{service:?}");
    }
}

/// A log says which of the services failed, and nothing of what it answered.
#[tokio::test]
async fn a_service_that_refuses_the_key_is_named() {
    let what_to_check = "Verify the connection, quota and input.";
    for (service, said) in [
        (
            AnswerService::Brave,
            "Brave Answers returned HTTP 401.".to_owned(),
        ),
        (
            AnswerService::Exa,
            format!("Exa returned HTTP 401. {what_to_check}"),
        ),
        (
            AnswerService::Grok,
            format!("xAI returned HTTP 401. {what_to_check}"),
        ),
        (
            AnswerService::You,
            format!("You.com returned HTTP 401. {what_to_check}"),
        ),
    ] {
        let answer = ServiceBench::new(service).ask("no account").await;
        assert_eq!(answer.expect_err("a refusal").log, said);
    }
}

/// The host asks nothing of an account without a model. A plugin that is asked all the same sends nothing.
#[tokio::test]
async fn grok_without_a_model_is_not_asked() {
    let mut bench = ServiceBench::new(AnswerService::Grok);
    bench.account.remove(MODEL_FIELD);
    assert!(bench.account.contains_key(KEY_FIELD));
    let error = bench.ask("Which salon?").await.expect_err("a failure");
    assert_eq!(error.kind, Failure::Halt);
    let sentence = "Configure a Grok model that supports web search.";
    assert_eq!((error.log.as_str(), error.person), (sentence, None));
    assert_eq!(bench.supplier.asked().len(), 0);
}

/// Of what the operator set only the name of the model is used. The key stays the one of the account.
#[tokio::test]
async fn grok_asks_the_model_of_the_operator_with_the_key_of_the_account() {
    let mut bench = ServiceBench::new(AnswerService::Grok);
    bench.account.remove(MODEL_FIELD);
    let set = json!({ "XAI_API_KEY": "operators-key", "XAI_MODEL": "grok-of-the-operator" });
    bench.settings = set.as_object().expect("an object").clone();
    let answer = bench.ask("Which salon?").await.expect("an answer");
    let details = json!(answer.observations[0])["details"].clone();
    assert_eq!(details["requestedModel"], "grok-of-the-operator");
    let asked = bench.supplier.asked();
    let [request] = asked.as_slice() else {
        panic!("one request, not {asked:?}");
    };
    let key = request
        .headers
        .iter()
        .find(|(name, _)| name == "authorization");
    let key = key.map(|(_, value)| value.as_str());
    assert_eq!(key, Some("Bearer made-up-key"));
}

#[tokio::test]
async fn an_answer_of_grok_that_stops_before_the_end_says_so() {
    let bench = ServiceBench::new(AnswerService::Grok);
    for (prompt, truncated) in [("a long story", json!(true)), ("Which salon?", Value::Null)] {
        let answer = bench.ask(prompt).await.expect("an answer");
        assert_eq!(
            json!(answer.observations[0])["details"]["truncated"],
            truncated
        );
    }
}

#[tokio::test]
async fn a_question_for_a_project_without_a_host_is_not_sent() {
    for service in AnswerService::ALL {
        let bench = ServiceBench::new(service);
        let [workspace, _] = two_workspaces();
        let mut request = asking("a project", "Which salon?").request;
        "https://".clone_into(&mut request.project.domain);
        let answer = bench.provider().run(&call_in(&workspace), request).await;
        assert_eq!(answer.expect_err("a refusal").code, "invalid_project");
        assert_eq!(bench.supplier.asked().len(), 0, "{service:?}");
    }
}

/// Brave is asked in the place and the language of the project, so the answer is told as one for them. The others get
/// neither, so nobody knows for whom they answered.
#[tokio::test]
async fn only_brave_answers_for_the_place_of_the_project() {
    for service in AnswerService::ALL {
        let result = ServiceBench::new(service).ask("Which salon?").await;
        let told = json!(result.expect("an answer").observations[0]);
        let expected = if service == AnswerService::Brave {
            json!("GB")
        } else {
            Value::Null
        };
        assert_eq!(told["details"]["market"], expected, "{service:?}");
    }
}
