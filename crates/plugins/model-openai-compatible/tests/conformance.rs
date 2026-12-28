// SPDX-License-Identifier: Apache-2.0
//! A server behind the chat interface keeps the rules of a model, over made-up answers in the documented form of the
//! interface.
#![allow(
    clippy::expect_used,
    reason = "a helper of the bench stops where the bench is set up wrong"
)]

use std::sync::{Arc, Mutex, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Call, Nothing};
use ever_pinler_core::secret::Secret;
use ever_pinler_model_api::testing::conformance::{self, Bench, Situation, sample_reply};
use ever_pinler_model_api::{
    Abilities, ChatRequest, DataPolicy, Description, Message, ModelChat, ModelError, SchemaSupport,
};
use ever_pinler_plugin_api::host::{Credentials, HostHandle};
use ever_pinler_plugin_api::outbound::{HttpRequest, HttpStream, Outbound, OutboundError};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_model_openai_compatible::{ModelOpenAiCompatible, NO_ADDRESS, NOT_SECURE};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use serde_json::{Value, json};

const EXCHANGES: &str = include_str!("../fixtures/exchanges.json");
const ACCOUNT: &[(&str, &str)] = &[
    ("address", "http://localhost:11434/v1"),
    ("apiKey", "made-up-server-key"),
    ("model", "made-up-model"),
];
const STREAMS: [(&str, &[u8]); 3] = [
    (
        "answers.sse",
        include_bytes!("../fixtures/streams/answers.sse"),
    ),
    (
        "calls-a-tool.sse",
        include_bytes!("../fixtures/streams/calls-a-tool.sse"),
    ),
    ("cut.sse", include_bytes!("../fixtures/streams/cut.sse")),
];

/// The exchanges of these names, as one file, their streams given in pieces of a few bytes.
fn recorded(names: &[&str]) -> Recorded {
    let file: Value = serde_json::from_str(EXCHANGES).expect("the exchanges");
    let all = file["exchanges"].as_array().expect("a list").iter();
    let fitting = all.filter(|one| names.contains(&one["name"].as_str().unwrap_or_default()));
    let chosen: Vec<&Value> = fitting.collect();
    assert_eq!(chosen.len(), names.len(), "every exchange of {names:?}");
    let text = json!({ "exchanges": chosen }).to_string();
    let recorded = Recorded::from_files(&[&text]).in_pieces(7);
    let given = STREAMS.iter();
    given.fold(recorded, |recorded, (name, bytes)| {
        recorded.with_file(name, *bytes)
    })
}

/// The service of the bench: the exchanges of the situation it was told last.
#[derive(Default)]
struct Service(Mutex<Option<Arc<Recorded>>>);

impl Service {
    fn now(&self) -> Option<Arc<Recorded>> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn meet(&self, names: &[&str]) {
        let next = Arc::new(recorded(names));
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(next);
    }
}

#[async_trait]
impl Outbound for Service {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let recorded = self.now().expect("a situation before the call");
        recorded.open(request).await
    }

    async fn text_records(&self, name: &str) -> Result<Vec<String>, OutboundError> {
        let recorded = self.now().expect("a situation before the call");
        recorded.text_records(name).await
    }
}

/// A model of this plugin, for an account with these values, served by this service.
fn model_of(account: &[(&str, &str)], service: Arc<dyn Outbound>) -> Arc<dyn ModelChat> {
    let values = account
        .iter()
        .map(|(name, value)| ((*name).to_owned(), Secret::new(*value)));
    let plugin = ModelOpenAiCompatible;
    let host = HostHandle::builder(plugin.manifest().id, Arc::new(FixedClock::at(TEST_NOW)))
        .credentials(Credentials::new(values.collect()))
        .outbound(service)
        .build();
    let mut registrar = Registrar::default();
    plugin.register(&mut registrar);
    let registrations = registrar.into_registrations();
    let registration = registrations.first().expect("a registration");
    let contract = (registration.factory)(host).expect("the model");
    contract.get::<dyn ModelChat>().expect("a model")
}

struct ServerBench {
    service: Arc<Service>,
}

#[async_trait]
impl Bench for ServerBench {
    fn model(&self) -> Arc<dyn ModelChat> {
        let service: Arc<dyn Outbound> = self.service.clone();
        model_of(ACCOUNT, service)
    }

    fn expected(&self) -> Description {
        let abilities = Abilities {
            schema: SchemaSupport::PlainJson,
            tools: true,
            streaming: true,
            images: true,
        };
        Description {
            abilities,
            data: DataPolicy::ThisComputer,
            default_model: Some("made-up-model".to_owned()),
        }
    }

    fn answers_configured(&self) -> bool {
        false
    }

    async fn next(&self, situation: Situation) -> bool {
        let names: &[&str] = match situation {
            Situation::Answers(reply) => {
                assert_eq!(reply, sample_reply(), "the answer the streams hold");
                &["answers"]
            }
            Situation::CallsTool(called) => {
                assert_eq!(called.input, json!({ "place": "the salon" }));
                &["calls a tool"]
            }
            Situation::Offers(_) => &["offers models"],
            Situation::Fails(ModelError::Unavailable) => &["busy"],
            Situation::Fails(ModelError::Refused) => &["refused"],
            Situation::Fails(ModelError::InvalidAnswer) => &["cut off"],
            Situation::Fails(ModelError::LimitReached) => &["over the limit"],
            Situation::Fails(ModelError::NotConfigured) => &["a revoked key"],
        };
        self.service.meet(names);
        true
    }
}

#[tokio::test]
async fn a_server_keeps_the_rules_of_a_model() {
    let bench = ServerBench {
        service: Arc::new(Service::default()),
    };
    conformance::model(&bench).await;
}

fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

fn question() -> ChatRequest {
    ChatRequest::new(
        vec![Message::user("When is the salon open on Sundays?")],
        100,
    )
}

#[tokio::test]
async fn a_hosted_server_without_a_key_is_asked_without_one() {
    let service = Arc::new(Service::default());
    service.meet(&["a hosted server"]);
    let hosted = [
        ("address", "https://models.example.com/v1/"),
        ("model", "made-up-model"),
    ];
    let model = model_of(&hosted, service.clone());
    let description = model
        .describe(&call(), Nothing {})
        .await
        .expect("a description");
    let outside = DataPolicy::Outside {
        provider: "models.example.com".to_owned(),
    };
    assert_eq!(description.data, outside);
    let reply = model
        .complete(&call(), question())
        .await
        .expect("an answer");
    assert_eq!(reply, sample_reply());
    let asked = service.now().expect("a service").asked();
    let sent = asked.first().expect("a request");
    assert_eq!(
        sent.url.as_str(),
        "https://models.example.com/v1/chat/completions"
    );
    let keys = sent
        .headers
        .iter()
        .filter(|(name, _)| name == "authorization");
    assert_eq!(keys.count(), 0);
}

#[tokio::test]
async fn a_server_outside_this_computer_is_reached_only_over_https() {
    let service = Arc::new(Service::default());
    service.meet(&["answers"]);
    let plain = [
        ("address", "http://models.example.com/v1"),
        ("apiKey", "made-up-server-key"),
        ("model", "made-up-model"),
    ];
    let model = model_of(&plain, service.clone());
    let failed = model
        .complete(&call(), question())
        .await
        .expect_err("not secure");
    assert_eq!(ModelError::of(&failed), Some(ModelError::NotConfigured));
    assert_eq!(failed.person.as_deref(), Some(NOT_SECURE));
    let asked = service.now().expect("a service").asked();
    assert_eq!(asked, Vec::<HttpRequest>::new());
}

#[tokio::test]
async fn an_address_that_is_no_web_address_is_named_before_any_call() {
    let service = Arc::new(Service::default());
    service.meet(&["answers"]);
    let wrong = [("address", "localhost:11434"), ("model", "made-up-model")];
    let model = model_of(&wrong, service.clone());
    let failed = model
        .complete(&call(), question())
        .await
        .expect_err("no address");
    assert_eq!(ModelError::of(&failed), Some(ModelError::NotConfigured));
    assert_eq!(failed.person.as_deref(), Some(NO_ADDRESS));
    let asked = service.now().expect("a service").asked();
    assert_eq!(asked, Vec::<HttpRequest>::new());
}
