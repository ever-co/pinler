// SPDX-License-Identifier: Apache-2.0
//! Answer engines asked over HTTP.
//!
//! A preset describes one supplier in a YAML file: where it answers, which credential holds its key, and the routes it
//! serves, each a model with its prices and the way it searches the web, if it does. [`WireEngine`] serves the routes of
//! every preset whose account a workspace filled in, asks them through the host's guarded client and reads the answer
//! back with its links, through the interface its supplier speaks: the chat interface many suppliers share, the
//! responses interface, the messages interface or the content-generation interface.
//!
//! A plugin holds its preset files in a [`BuiltIn`], says what they need in its manifest with [`with_presets`] and
//! registers the engine with [`provide`]. The feature `testing` adds the bench its tests run the kit on.

mod chat;
mod engine;
mod gemini;
mod messages;
mod plugin;
mod preset;
mod read;
mod responses;
#[cfg(feature = "testing")]
pub mod testing;

pub use engine::WireEngine;
pub use plugin::{BuiltIn, provide, with_presets};
pub use preset::{
    ANSWER_TOKENS, Preset, PresetRoute, QUESTION_TOKENS, SEARCH_QUESTION_TOKENS, Search,
    TokenPrices, Wire, read_presets,
};
