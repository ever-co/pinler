// SPDX-License-Identifier: Apache-2.0
//! Answer engines of xAI, through its responses interface: a Grok model on its own, or with its web search told the
//! country of the market; the answer cites the pages it used.
//!
//! The preset in `presets/` holds the address, the credential field of the key and the routes with their prices as the
//! supplier's own page gives them. A route key is `xai.<route>`.

use ever_pinler_answer_wire::{BuiltIn, provide, with_presets};
use ever_pinler_core::async_trait;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

/// The preset of this plugin.
pub static PRESETS: BuiltIn = BuiltIn::new(&[("xai.yaml", include_str!("../presets/xai.yaml"))]);

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Xai;

#[async_trait]
impl Plugin for Xai {
    fn manifest(&self) -> Manifest {
        let manifest = Manifest::plugin(
            PluginId::from_static("ever.answer.xai"),
            "xAI answer engines",
            "Asks the Grok models of xAI, with or without its web search told the country.",
            Version::new(0, 1, 0),
        );
        with_presets(manifest, &PRESETS)
    }

    fn register(&self, registrar: &mut Registrar) {
        provide(registrar, &PRESETS);
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says() {
        assert_eq!(registration_problems(&Xai), Vec::<String>::new());
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        let manifest = Xai.manifest();
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
        assert!(!manifest.fake);
        let key = ["xai_api_key"];
        assert!(manifest.credentials.is_complete(&key.into_iter().collect()));
        assert_eq!(PRESETS.presets().expect("its preset").len(), 1);
    }
}
