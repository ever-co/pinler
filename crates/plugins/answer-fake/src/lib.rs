// SPDX-License-Identifier: Apache-2.0
//! Answer engines that answer from a file, for tests and the demonstration workspace.
//!
//! `fixtures/engines.json` holds three made-up routes, one of each kind, and their answers: a model without search
//! with a slow mode, a model with search that shows its searches, and a consumer app that asks only from its default
//! place and returns a sponsored block and a product card. A test may load a file of its own with
//! [`AnswerFake::from_file`], take a route down and up again, and read what was asked. The plugin carries the fake mark,
//! so a hosted server refuses to start with it.

mod engine;
mod file;

use std::sync::Arc;

use ever_pinler_answer_engine_api::AnswerEngine;
use ever_pinler_core::async_trait;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

pub use engine::FakeEngine;
pub use file::{EngineFile, Fails, Recorded, Seconds};

/// The file of the built-in fake.
pub const ENGINES: &str = include_str!("../fixtures/engines.json");

/// The plugin around a [`FakeEngine`]. Every connection shares its engine.
#[derive(Debug, Clone)]
pub struct AnswerFake(pub FakeEngine);

impl AnswerFake {
    /// The engines a file describes.
    ///
    /// # Errors
    ///
    /// When the file is no description of fake engines, or contradicts itself.
    pub fn from_file(text: &str) -> Result<Self, String> {
        Ok(Self(FakeEngine::new(EngineFile::read(text)?)))
    }

    /// The built-in engines.
    ///
    /// # Errors
    ///
    /// When the file of this crate is wrong, which its tests show.
    pub fn built_in() -> Result<Self, String> {
        Self::from_file(ENGINES)
    }
}

#[async_trait]
impl Plugin for AnswerFake {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.answer.fake"),
            "Made-up answer engines",
            "Answers from a file, for tests and demonstrations.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn AnswerEngine>()
        .fake()
    }

    fn register(&self, registrar: &mut Registrar) {
        let engine = self.0.clone();
        registrar.provide::<dyn AnswerEngine>(move |_| Ok(Arc::new(engine.clone())));
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says() {
        let plugin = AnswerFake::built_in().expect("the file of this crate");
        assert_eq!(registration_problems(&plugin), Vec::<String>::new());
        let manifest = plugin.manifest();
        assert!(manifest.fake);
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    }
}
