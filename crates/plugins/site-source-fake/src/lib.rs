// SPDX-License-Identifier: Apache-2.0
//! The fake source of the customer's own data as a plugin, for a server under test and the demo.
//!
//! The source itself lives with the contract, [`FakeSource`]: rows from a file, each day scaled by a factor of
//! its own. The plugin carries the fake mark and is not in the build.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_site_source_api::SiteSource;
pub use ever_pinler_site_source_api::fake::FakeSource;

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.site-source.fake");

/// The plugin around one fake source. A test keeps a copy of the source to steer it.
#[derive(Debug, Clone)]
pub struct SiteSourceFake(pub FakeSource);

#[async_trait]
impl Plugin for SiteSourceFake {
    fn manifest(&self) -> Manifest {
        let summary = "Gives made-up search rows, visits and index answers from a file, for tests.";
        Manifest::plugin(
            PLUGIN_ID,
            "Made-up site data",
            summary,
            Version::new(0, 1, 0),
        )
        .provides::<dyn SiteSource>()
        .fake()
    }

    fn register(&self, registrar: &mut Registrar) {
        let source = self.0.clone();
        registrar.provide::<dyn SiteSource>(move |_| Ok(Arc::new(source.clone())));
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn the_manifest_is_sound_and_matches_what_is_registered() {
        let plugin = SiteSourceFake(FakeSource::sample().expect("the sample"));
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(registration_problems(&plugin), Vec::<String>::new());
        let manifest = plugin.manifest();
        assert!(manifest.fake);
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    }
}
