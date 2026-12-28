// SPDX-License-Identifier: Apache-2.0
//! A source-control host in memory, stored as `github` so saved connections and sends point at it in tests.
//!
//! It holds a small repository, `lists/awesome-salons`, and the account `ada-example`. It forks, branches, writes and
//! opens threads as a host does, words its failures as the old client did, and fails as a test asks: unreachable, a
//! status, a limit, too large an answer, an answer without what the step needs, or a lost answer after the work was
//! done. The plugin carries the fake mark, so a hosted server refuses to start with it.

mod host;
mod state;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use ever_pinler_plugin_api::{Capability, Version};
use ever_pinler_source_control_api::SourceControl;

pub use host::{
    FakeHost, SAMPLE_ABSENT, SAMPLE_CONTENT, SAMPLE_LOGIN, SAMPLE_NOW, SAMPLE_PATH, SAMPLE_TOKEN,
    SAMPLE_UPSTREAM,
};
pub use state::Next;

/// The id the source-control host is stored under.
pub const STORED_ID: &str = "github";

/// The plugin around a [`FakeHost`]. Every connection shares the host and holds its own token.
#[derive(Debug, Clone, Default)]
pub struct SourceFake(pub FakeHost);

#[async_trait]
impl Plugin for SourceFake {
    fn manifest(&self) -> Manifest {
        let token = CredentialField::secret("token", "Personal access token");
        let login = CredentialField::plain("login", "Account").optional();
        Manifest::plugin(
            PluginId::from_static("ever.source.fake"),
            "Test source host",
            "A source-control host in memory, for tests.",
            Version::new(0, 1, 0),
        )
        .stored_as(STORED_ID)
        .provides::<dyn SourceControl>()
        .credentials(CredentialsSchema::new(vec![token, login]))
        .capability(Capability::Secrets(vec!["token".to_owned()]))
        .fake()
    }

    fn register(&self, registrar: &mut Registrar) {
        let fake = self.0.clone();
        registrar.provide::<dyn SourceControl>(move |host| {
            let token = host
                .secret("token")
                .ok()
                .map(|secret| secret.reveal().to_owned());
            Ok(Arc::new(fake.connected_with(token)))
        });
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says_under_the_stored_id() {
        let plugin = SourceFake::default();
        assert_eq!(registration_problems(&plugin), Vec::<String>::new());
        let manifest = plugin.manifest();
        assert_eq!(manifest.saved_id(), "github");
        assert!(manifest.fake);
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    }
}
