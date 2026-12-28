// SPDX-License-Identifier: Apache-2.0
//! A writing model that answers what a test set, stored as `test-writer` as the old fixture writer was.
//!
//! A test gives the answers in order, from a file or one by one: a reply, its pieces, an error, and a gate that holds the
//! answer until the test opens it. The last answer stays for every call after it, as the old fixture kept its answer
//! until a test set another. The plugin carries the fake mark, so a hosted server refuses to start with it.

mod gate;
mod model;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::PluginId;
use ever_pinler_model_api::ModelChat;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use ever_pinler_plugin_api::{Capability, Version};

pub use model::{Asked, FakeModel, Scripted, ScriptedError};

/// The id the old fixture writer was stored under.
pub const STORED_ID: &str = "test-writer";

/// The plugin around a [`FakeModel`]. Every connection shares its answers.
#[derive(Debug, Clone, Default)]
pub struct ModelFake(pub FakeModel);

#[async_trait]
impl Plugin for ModelFake {
    fn manifest(&self) -> Manifest {
        let key = CredentialField::secret("apiKey", "API key");
        Manifest::plugin(
            PluginId::from_static("ever.model.fake"),
            "Test writer",
            "Answers what a test set, for tests.",
            Version::new(0, 1, 0),
        )
        .stored_as(STORED_ID)
        .provides::<dyn ModelChat>()
        .credentials(CredentialsSchema::new(vec![key]))
        .capability(Capability::Secrets(vec!["apiKey".to_owned()]))
        .fake()
    }

    fn register(&self, registrar: &mut Registrar) {
        let fake = self.0.clone();
        registrar.provide::<dyn ModelChat>(move |host| {
            let key = host
                .secret("apiKey")
                .ok()
                .map(|secret| secret.reveal().to_owned());
            Ok(Arc::new(fake.connected_with(key)))
        });
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says_under_the_old_id() {
        let plugin = ModelFake::default();
        assert_eq!(registration_problems(&plugin), Vec::<String>::new());
        let manifest = plugin.manifest();
        assert_eq!(manifest.saved_id(), "test-writer");
        assert!(manifest.fake);
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    }
}
