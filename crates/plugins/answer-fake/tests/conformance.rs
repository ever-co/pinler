// SPDX-License-Identifier: Apache-2.0
//! The built-in fake keeps the rules of an answer engine.
#![expect(
    clippy::expect_used,
    reason = "the helpers of a test stop it where it fails"
)]

use std::sync::Arc;

use ever_pinler_answer_engine_api::testing::conformance::{self, Bench, Case, Ran};
use ever_pinler_answer_engine_api::{
    AnswerEngine, Asked, EMPTY_QUESTION, EngineAnswer, Market, Mode, QuestionPlan,
};
use ever_pinler_core::contract::Failure;
use ever_pinler_plugin_answer_fake::{AnswerFake, ENGINES, EngineFile, FakeEngine};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Plugin;
use ever_pinler_test_utils::{call_in, two_workspaces};

fn recorded(engine: &str, prompt: Option<&str>) -> EngineAnswer {
    let file = EngineFile::read(ENGINES).expect("the file of the crate");
    let found = file
        .answers
        .into_iter()
        .find(|one| one.engine == engine && one.prompt.as_deref() == prompt);
    found.expect("a recorded answer").answer
}

fn answered(answer: EngineAnswer) -> Ran {
    Ran::Asked(Asked::Answered { answer })
}

fn plan(price_micros: u64, seconds: u32, default_place: bool) -> QuestionPlan {
    QuestionPlan {
        price_micros,
        seconds,
        default_place,
    }
}

fn the_ticket() -> String {
    call_in(&two_workspaces()[0]).id.to_string()
}

struct BuiltIn(AnswerFake);

impl Bench for BuiltIn {
    fn engine(&self) -> Arc<dyn AnswerEngine> {
        Arc::new(self.0.0.clone())
    }

    fn manifest(&self) -> Manifest {
        self.0.manifest()
    }

    fn cases(&self) -> Vec<Case> {
        let salons = "best salon booking app";
        let mut far = recorded("fake-search", Some(salons));
        far.default_place = true;
        vec![
            Case::new("a model", "fake-model", salons)
                .plans(plan(2_000, 20, false))
                .asks(answered(recorded("fake-model", Some(salons)))),
            Case::new("a refusal", "fake-model", "who runs birch")
                .plans(plan(2_000, 20, false))
                .asks(answered(recorded("fake-model", None))),
            Case::new("a slow question", "fake-model", salons)
                .mode(Mode::Slow)
                .plans(plan(1_000, 3_600, false))
                .asks(Ran::Asked(Asked::Queued {
                    ticket: the_ticket(),
                    wait_seconds: 3_600,
                })),
            Case::new("with search", "fake-search", "Best salon booking app ")
                .from(Market::new("DE", "de"))
                .plans(plan(10_000, 20, false))
                .asks(answered(recorded("fake-search", Some(salons)))),
            Case::new("from a country it cannot reach", "fake-search", salons)
                .from(Market::new("FR", "fr"))
                .plans(plan(10_000, 20, true))
                .asks(answered(far)),
            Case::new("a consumer app", "fake-app", salons)
                .plans(plan(4_000, 20, true))
                .asks(answered(recorded("fake-app", None))),
            Case::new("no question", "fake-app", "  ").refuses(EMPTY_QUESTION),
        ]
    }
}

#[tokio::test]
async fn the_built_in_fake_keeps_the_rules_of_an_engine() {
    let fake = AnswerFake::built_in().expect("the file of the crate");
    conformance::engine(&BuiltIn(fake)).await;
}

#[tokio::test]
async fn a_route_that_is_down_fails_until_it_is_up() {
    let engine: FakeEngine = AnswerFake::built_in().expect("the file").0;
    let call = call_in(&two_workspaces()[0]);
    let question = Case::new("a model", "fake-model", "best salon booking app").question;
    engine.down("fake-model");
    let failed = engine.ask(&call, question.clone()).await.expect_err("down");
    assert_eq!(failed.kind, Failure::Retry);
    engine.up("fake-model");
    let asked = engine.ask(&call, question.clone()).await.expect("up again");
    assert!(matches!(asked, Asked::Answered { .. }));
    assert_eq!(engine.asked(), [question.clone(), question]);
}
