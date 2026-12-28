// SPDX-License-Identifier: Apache-2.0
//! Answer engines of Gemini, through its content-generation interface: a model on its own, or grounded in Google
//! Search, which shows its queries and the pages it used and runs from the supplier's default place.
//!
//! The preset in `presets/` holds the address, the credential field of the key and the routes with their prices as the
//! supplier's own page gives them. A route key is `gemini.<route>`.

use ever_pinler_answer_wire::{BuiltIn, provide, with_presets};
use ever_pinler_core::async_trait;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

/// The preset of this plugin.
pub static PRESETS: BuiltIn =
    BuiltIn::new(&[("gemini.yaml", include_str!("../presets/gemini.yaml"))]);

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Gemini;

#[async_trait]
impl Plugin for Gemini {
    fn manifest(&self) -> Manifest {
        let manifest = Manifest::plugin(
            PluginId::from_static("ever.answer.gemini"),
            "Gemini answer engines",
            "Asks the Gemini models of Google, with or without grounding in Google Search, which shows its queries.",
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
        assert_eq!(registration_problems(&Gemini), Vec::<String>::new());
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        let manifest = Gemini.manifest();
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
        assert!(!manifest.fake);
        let key = ["gemini_api_key"];
        assert!(manifest.credentials.is_complete(&key.into_iter().collect()));
        assert_eq!(PRESETS.presets().expect("its preset").len(), 1);
    }
}
