// SPDX-License-Identifier: Apache-2.0
//! The made-up mailbox as a plugin, for a server under test and the demo.
//!
//! The mailbox itself lives with the contract, [`FakeMailbox`]: it holds the mails of a file and those a test puts into
//! it. The plugin carries the fake mark and is not in the build.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::PluginId;
use ever_pinler_mailbox_api::Mailbox;
pub use ever_pinler_mailbox_api::fake::{FakeMailbox, MailboxFile};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.mailbox-fake");

/// The plugin around one made-up mailbox. A test keeps a copy of the mailbox to put mails into it.
#[derive(Clone)]
pub struct MailboxFake(pub FakeMailbox);

#[async_trait]
impl Plugin for MailboxFake {
    fn manifest(&self) -> Manifest {
        let summary = "Shows the mails of a file as a mailbox, for tests.";
        Manifest::plugin(PLUGIN_ID, "Made-up mailbox", summary, Version::new(0, 1, 0))
            .provides::<dyn Mailbox>()
            .fake()
    }

    fn register(&self, registrar: &mut Registrar) {
        let mailbox = self.0.clone();
        registrar.provide::<dyn Mailbox>(move |_| Ok(Arc::new(mailbox.clone())));
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_mail_api::Address;
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn the_manifest_is_sound_and_matches_what_is_registered() {
        let address = Address::parse("news@example.com").expect("an address");
        let plugin = MailboxFake(FakeMailbox::new(address));
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(registration_problems(&plugin), Vec::<String>::new());
        let manifest = plugin.manifest();
        assert!(manifest.fake);
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    }
}
