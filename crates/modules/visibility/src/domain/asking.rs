// SPDX-License-Identifier: Apache-2.0
//! The question an engine is asked for one prompt: its own words, from its own market. A variant is asked in its own
//! language and country, not in those of the prompt it is grouped under.

use ever_pinler_answer_engine_api::{Market, Mode, Question};

use crate::tables::setup::prompt;

/// The question of a prompt or a variant on one route of an engine.
pub(crate) fn question(prompt: &prompt::Model, engine: &str, mode: Mode) -> Question {
    Question {
        engine: engine.to_owned(),
        prompt: prompt.text.clone(),
        market: Market::new(&prompt.country, &prompt.language),
        mode,
    }
}
