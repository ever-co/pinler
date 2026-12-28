// SPDX-License-Identifier: Apache-2.0
//! A provider that returns answers keeps the rules of an answer engine through the adapter, over what the old provider
//! of consumer surfaces returned for recorded supplier replies.
#![expect(
    clippy::expect_used,
    reason = "the helpers of a test stop it where it fails"
)]

use std::sync::Arc;

use ever_pinler_answer_engine_api::testing::conformance::{self, Bench, Case, Ran};
use ever_pinler_answer_engine_api::{
    AnswerEngine, AnswerFormat, Asked, EMPTY_QUESTION, EngineAnswer, Link, Market, QuestionPlan,
    Searches, SearchesOffer,
};
use ever_pinler_answer_via_research::{AnswerViaResearch, CallPrice};
use ever_pinler_core::contract::Failure;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Plugin;
use ever_pinler_plugin_research_fake::ResearchFake;

const SURFACES: &str = include_str!("fixtures/answer-surfaces.json");

/// The price of a call of the first supplier of the adapter's table, for the recorded surfaces.
const PRICES: &[CallPrice] = &[CallPrice {
    provider: "answer-surfaces",
    micros: 4_000,
    priced_on: "2026-12-21",
    plan: "the price of a call of the first supplier of the table",
}];

const ASKED: &str = "Which page describes the process?";

struct Recorded {
    fake: ResearchFake,
}

fn planned() -> QuestionPlan {
    QuestionPlan {
        price_micros: 4_000,
        seconds: 30,
        default_place: false,
    }
}

fn link(url: &str, title: &str) -> Link {
    Link {
        url: url.to_owned(),
        title: Some(title.to_owned()),
    }
}

fn answered(text: &str, links: Vec<Link>, model: Option<&str>) -> Ran {
    let mut answer = EngineAnswer::plain(text, SearchesOffer::Hidden);
    answer.format = AnswerFormat::Markdown;
    answer.links = links;
    answer.searches = Searches::none(SearchesOffer::Hidden);
    answer.model_version = model.map(str::to_owned);
    Ran::Asked(Asked::Answered { answer })
}

impl Bench for Recorded {
    fn engine(&self) -> Arc<dyn AnswerEngine> {
        let manifest = self.fake.manifest();
        let engine = AnswerViaResearch::new(self.fake.provider(), &manifest, PRICES);
        Arc::new(engine.expect("the surfaces serve as engines"))
    }

    fn manifest(&self) -> Manifest {
        self.fake.manifest()
    }

    fn cases(&self) -> Vec<Case> {
        let claim = || vec![link("https://research.example/claim", "Observed source")];
        let recorded = "  A recorded statement.\n";
        vec![
            Case::new("a recorded turn of chatgpt", "chatgpt", ASKED)
                .plans(planned())
                .asks(answered(recorded, claim(), Some("fixture model"))),
            Case::new("a recorded turn of gemini", "gemini", ASKED)
                .from(Market::new("DE", "de"))
                .plans(planned())
                .asks(answered(recorded, claim(), Some("fixture model"))),
            Case::new(
                "a surface that gave nothing",
                "gemini",
                "Is anything there?",
            )
            .plans(planned())
            .asks(answered("", Vec::new(), None)),
            Case::new(
                "a recorded answer of google ai mode",
                "google-ai-mode",
                "Where is the evidence?",
            )
            .plans(planned())
            .asks(answered(
                "Supplier Markdown with different formatting.",
                vec![
                    link("https://example.org/help", "Help"),
                    link("https://source.example/item", "Source"),
                    link("https://unlinked.example/other", "Background"),
                ],
                None,
            )),
            Case::new("a busy supplier", "chatgpt", "A busy supplier?")
                .plans(planned())
                .asks(Ran::Fails(Failure::Retry)),
            Case::new("an empty question", "chatgpt", "  ").refuses(EMPTY_QUESTION),
        ]
    }
}

#[tokio::test]
async fn answer_surfaces_keep_the_rules_of_an_answer_engine() {
    let fake = ResearchFake::from_file(SURFACES).expect("the recorded surfaces");
    conformance::engine(&Recorded { fake }).await;
}
