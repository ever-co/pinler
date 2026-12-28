// SPDX-License-Identifier: Apache-2.0
//! Every route of every preset keeps the rules of an answer engine, over made-up replies in each supplier's form.

use ever_pinler_answer_engine_api::testing::conformance;
use ever_pinler_answer_wire::testing::{PresetBench, engine};
use ever_pinler_core::contract::{Failure, Nothing};
use ever_pinler_plugin_answer_openai_compatible::{OpenAiCompatible, PRESETS};
use ever_pinler_plugin_api::testing::recorded::Recorded;

const EXCHANGES: &str = include_str!("../fixtures/exchanges.json");
const ANSWERS: &str = include_str!("../fixtures/answers.json");
/// An account with every supplier, and a made-up server of the workspace with one model.
const ACCOUNT: &[(&str, &str)] = &[
    ("openai_api_key", "made-up-openai-key"),
    ("openrouter_api_key", "made-up-openrouter-key"),
    ("deepseek_api_key", "made-up-deepseek-key"),
    ("qwen_api_key", "made-up-qwen-key"),
    ("kimi_api_key", "made-up-kimi-key"),
    ("glm_api_key", "made-up-glm-key"),
    ("doubao_api_key", "made-up-doubao-key"),
    ("local_address", "http://models.test:11434/v1"),
    ("local_models", "llama3.2:3b"),
];

fn bench() -> PresetBench {
    PresetBench::new(&OpenAiCompatible, &PRESETS, ACCOUNT, EXCHANGES, ANSWERS)
        .fails(
            "a busy supplier",
            "deepseek.flash",
            "the supplier is busy",
            Failure::Retry,
        )
        .fails(
            "a revoked key",
            "openai.nano",
            "a key that was revoked",
            Failure::Halt,
        )
        .fails(
            "no answer in time",
            "kimi.k3",
            "nobody answers",
            Failure::Permanent,
        )
}

#[tokio::test]
async fn every_route_keeps_the_rules_of_an_answer_engine() {
    conformance::engine(&bench()).await;
}

#[test]
fn the_prices_come_from_the_presets() {
    let bench = bench();
    let price = |key: &str| bench.plan(key).price_micros;
    assert_eq!(
        price("deepseek.flash"),
        60 + 960,
        "200 tokens in and 800 out at 0.30 and 1.20 a million"
    );
    assert_eq!(
        price("openai.search"),
        3_750 + 8_000 + 10_000,
        "a search reads 3,000 tokens and costs one cent"
    );
    assert_eq!(
        price("local.llama3-2-3b"),
        0,
        "a server of the workspace is free"
    );
    assert!(
        bench.plan("glm.flash-search").default_place,
        "its search runs from where the supplier runs it"
    );
    assert!(
        !bench.plan("openai.search").default_place,
        "a search model told the country asks from there"
    );
}

#[tokio::test]
async fn a_workspace_gets_the_routes_of_the_suppliers_it_has_keys_for() {
    let account = [("qwen_api_key", "made-up-qwen-key")];
    let engine = engine(
        &OpenAiCompatible,
        &account,
        Recorded::from_files(&[EXCHANGES]),
    );
    let call = ever_pinler_test_utils::call_in(&ever_pinler_test_utils::two_workspaces()[0]);
    let routes = engine.routes(&call, Nothing {}).await.expect("routes");
    let keys: Vec<String> = routes.routes.into_iter().map(|route| route.id).collect();
    assert_eq!(keys, ["qwen.flash", "qwen.flash-search", "qwen.plus"]);
}
