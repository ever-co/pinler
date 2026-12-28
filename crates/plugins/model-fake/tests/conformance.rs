// SPDX-License-Identifier: Apache-2.0
//! The fake keeps the rules of every model, with each set of abilities a provider can have.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_model_api::testing::conformance::{self, Bench, LIMIT_WAIT, Situation};
use ever_pinler_model_api::{
    Abilities, ChatReply, DataPolicy, Description, ModelChat, ModelError, SchemaSupport, Stop,
};
use ever_pinler_plugin_model_fake::{FakeModel, Scripted};

struct FakeBench {
    fake: FakeModel,
    expected: Description,
}

impl FakeBench {
    fn with(abilities: Abilities, data: DataPolicy) -> Self {
        let fake = FakeModel::default();
        let expected = Description {
            abilities,
            data,
            default_model: Some("made-up-model".to_owned()),
        };
        fake.describe_as(expected.clone());
        Self { fake, expected }
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn model(&self) -> Arc<dyn ModelChat> {
        Arc::new(self.fake.connected_with(Some("made-up-key".to_owned())))
    }

    fn expected(&self) -> Description {
        self.expected.clone()
    }

    fn answers_configured(&self) -> bool {
        false
    }

    async fn next(&self, situation: Situation) -> bool {
        let answer = match situation {
            Situation::Answers(reply) => Scripted::reply(reply),
            Situation::CallsTool(called) => Scripted::reply(ChatReply {
                tool_calls: vec![called],
                stop: Stop::ToolCalls,
                ..ChatReply::text("")
            }),
            Situation::Offers(models) => {
                self.fake.offer(models);
                return true;
            }
            Situation::Fails(ModelError::LimitReached) => {
                Scripted::error(ModelError::LimitReached, "Over its limit.").wait(LIMIT_WAIT)
            }
            Situation::Fails(kind) => Scripted::error(kind, "It failed."),
        };
        self.fake.answer(answer).expect("a sound answer");
        true
    }
}

#[tokio::test]
async fn a_model_that_can_do_everything_but_pictures_keeps_the_rules() {
    conformance::model(&FakeBench::with(
        Abilities {
            schema: SchemaSupport::Native,
            tools: true,
            streaming: true,
            images: false,
        },
        DataPolicy::ThisComputer,
    ))
    .await;
}

#[tokio::test]
async fn a_model_that_only_answers_text_keeps_the_rules() {
    conformance::model(&FakeBench::with(
        Abilities {
            schema: SchemaSupport::None,
            tools: false,
            streaming: false,
            images: false,
        },
        DataPolicy::Outside {
            provider: "Example Models".to_owned(),
        },
    ))
    .await;
}

#[tokio::test]
async fn a_model_that_reads_pictures_keeps_the_rules() {
    conformance::model(&FakeBench::with(
        Abilities {
            schema: SchemaSupport::PlainJson,
            tools: false,
            streaming: true,
            images: true,
        },
        DataPolicy::HostedByEver,
    ))
    .await;
}
