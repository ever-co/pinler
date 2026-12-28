// SPDX-License-Identifier: Apache-2.0
//! Claude keeps the rules of a model, over made-up answers in the documented form of the messages interface.
#![allow(
    clippy::expect_used,
    reason = "a helper of the bench stops where the bench is set up wrong"
)]

use std::sync::{Arc, Mutex, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::secret::Secret;
use ever_pinler_model_api::testing::conformance::{self, Bench, Situation, sample_reply};
use ever_pinler_model_api::{
    Abilities, DataPolicy, Description, ModelChat, ModelError, SchemaSupport,
};
use ever_pinler_plugin_api::host::{Credentials, HostHandle};
use ever_pinler_plugin_api::outbound::{HttpRequest, HttpStream, Outbound, OutboundError};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_model_anthropic::ModelAnthropic;
use ever_pinler_test_utils::TEST_NOW;
use serde_json::{Value, json};

const EXCHANGES: &str = include_str!("../fixtures/exchanges.json");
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
    let plugin = ModelAnthropic;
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

struct ClaudeBench {
    service: Arc<Service>,
}

#[async_trait]
impl Bench for ClaudeBench {
    fn model(&self) -> Arc<dyn ModelChat> {
        let service: Arc<dyn Outbound> = self.service.clone();
        model_of(&[("apiKey", "made-up-anthropic-key")], service)
    }

    fn expected(&self) -> Description {
        let abilities = Abilities {
            schema: SchemaSupport::Native,
            tools: true,
            streaming: true,
            images: true,
        };
        Description {
            abilities,
            data: DataPolicy::Outside {
                provider: "Anthropic".to_owned(),
            },
            default_model: Some("claude-sonnet-5-5".to_owned()),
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
            Situation::Offers(_) => &["the second page of models", "the first page of models"],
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
async fn claude_keeps_the_rules_of_a_model() {
    let bench = ClaudeBench {
        service: Arc::new(Service::default()),
    };
    conformance::model(&bench).await;
}
