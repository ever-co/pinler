// SPDX-License-Identifier: Apache-2.0
//! A recorded answer as the visibility pages read it.

use std::sync::Arc;

use ever_pinler_answer_engine_api::{AnswerEngine, Asked, EngineAnswer, Market, Mode, Question};
use ever_pinler_answer_via_research::{AnswerViaResearch, CallPrice};
use ever_pinler_core::contract::Answer;
use ever_pinler_plugin_api::plugin::Plugin;
use ever_pinler_test_utils::{call_in, two_workspaces};

use super::old_calls::OldCall;
use super::replay::Replay;
use super::run::{account, provider_with};
use crate::values::text;

/// Asks the question of a recorded run through the answer engine that stands over `plugin`, which asks for no project.
/// The same requests must go out as in the recording. `provider` is the name of the plugin in the table of prices.
///
/// # Errors
///
/// When the plugin or the engine refuses the question or its answer.
pub async fn answer_for_no_project(
    plugin: &dyn Plugin,
    provider: &'static str,
    old: &OldCall,
) -> Answer<EngineAnswer> {
    let replay = Arc::new(Replay::new(old.exchanges.clone()));
    let outbound = Arc::clone(&replay);
    let contract = provider_with(plugin, &account(plugin, old), &old.settings, outbound)?;
    let price = CallPrice {
        provider,
        micros: 1_000,
        priced_on: "2026-12-24",
        plan: "made up for the tests",
    };
    let engine = AnswerViaResearch::new(contract, &plugin.manifest(), &[price]);
    let engine = engine.expect("a provider that offers surfaces to choose from");
    let asked = |name: &str| text(old.request.input.get(name)).to_owned();
    let project = &old.request.project;
    let question = Question {
        engine: asked("engine").replace('_', "-"),
        prompt: asked("prompt"),
        market: Market::new(project.market.as_str(), project.language.as_str()),
        mode: Mode::Fast,
    };
    let [workspace, _] = two_workspaces();
    let asked = engine.ask(&call_in(&workspace), question).await?;
    assert_eq!(replay.differences(), Vec::<String>::new());
    let Asked::Answered { answer } = asked else {
        panic!("the engine answers at once, not {asked:?}");
    };
    Ok(answer)
}
