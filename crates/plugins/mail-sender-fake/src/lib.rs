// SPDX-License-Identifier: Apache-2.0
//! The made-up mail service as a plugin, for a server under test and the demo.
//!
//! The service itself lives with the contract, [`FakeSender`]: it keeps every mail and sends none. The plugin carries the
//! fake mark and is not in the build.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::PluginId;
use ever_pinler_mail_sender_api::MailSender;
pub use ever_pinler_mail_sender_api::fake::FakeSender;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.mail-sender-fake");

/// The plugin around one made-up service. A test keeps a copy of the service to steer it.
#[derive(Clone)]
pub struct MailSenderFake(pub FakeSender);

#[async_trait]
impl Plugin for MailSenderFake {
    fn manifest(&self) -> Manifest {
        let summary = "Keeps the mails it is given and sends none, for tests.";
        Manifest::plugin(
            PLUGIN_ID,
            "Made-up mail service",
            summary,
            Version::new(0, 1, 0),
        )
        .provides::<dyn MailSender>()
        .fake()
    }

    fn register(&self, registrar: &mut Registrar) {
        let sender = self.0.clone();
        registrar.provide::<dyn MailSender>(move |_| Ok(Arc::new(sender.clone())));
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::clock::SystemClock;
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn the_manifest_is_sound_and_matches_what_is_registered() {
        let plugin = MailSenderFake(FakeSender::new(Arc::new(SystemClock)));
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(registration_problems(&plugin), Vec::<String>::new());
        let manifest = plugin.manifest();
        assert!(manifest.fake);
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    }
}
