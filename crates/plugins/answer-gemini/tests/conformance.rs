// SPDX-License-Identifier: Apache-2.0
//! Every route keeps the rules of an answer engine, over made-up replies in the supplier's documented form.

use ever_pinler_answer_engine_api::testing::conformance;
use ever_pinler_answer_wire::testing::PresetBench;
use ever_pinler_core::contract::Failure;
use ever_pinler_plugin_answer_gemini::{Gemini, PRESETS};

const EXCHANGES: &str = include_str!("../fixtures/exchanges.json");
const ANSWERS: &str = include_str!("../fixtures/answers.json");
const ACCOUNT: &[(&str, &str)] = &[("gemini_api_key", "made-up-gemini-key")];

#[tokio::test]
async fn every_route_keeps_the_rules_of_an_answer_engine() {
    let bench = PresetBench::new(&Gemini, &PRESETS, ACCOUNT, EXCHANGES, ANSWERS)
        .fails(
            "a busy supplier",
            "gemini.flash-lite",
            "the supplier is busy",
            Failure::Retry,
        )
        .fails(
            "a revoked key",
            "gemini.flash-lite-search",
            "a key that was revoked",
            Failure::Halt,
        )
        .fails(
            "a failure nothing is charged for",
            "gemini.flash-lite",
            "the supplier fails",
            Failure::Retry,
        )
        .fails(
            "a failure after a search that may be charged for",
            "gemini.flash-lite-search",
            "the supplier fails",
            Failure::Permanent,
        );
    conformance::engine(&bench).await;
}
