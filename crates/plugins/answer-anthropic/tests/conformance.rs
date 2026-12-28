// SPDX-License-Identifier: Apache-2.0
//! Every route keeps the rules of an answer engine, over made-up replies in the supplier's documented form.

use ever_pinler_answer_engine_api::testing::conformance;
use ever_pinler_answer_wire::testing::PresetBench;
use ever_pinler_core::contract::Failure;
use ever_pinler_plugin_answer_anthropic::{Anthropic, PRESETS};

const EXCHANGES: &str = include_str!("../fixtures/exchanges.json");
const ANSWERS: &str = include_str!("../fixtures/answers.json");
const ACCOUNT: &[(&str, &str)] = &[("anthropic_api_key", "made-up-anthropic-key")];

#[tokio::test]
async fn every_route_keeps_the_rules_of_an_answer_engine() {
    let bench = PresetBench::new(&Anthropic, &PRESETS, ACCOUNT, EXCHANGES, ANSWERS)
        .fails(
            "a busy supplier",
            "anthropic.haiku",
            "the supplier is busy",
            Failure::Retry,
        )
        .fails(
            "a revoked key",
            "anthropic.sonnet",
            "a key that was revoked",
            Failure::Halt,
        );
    conformance::engine(&bench).await;
}
