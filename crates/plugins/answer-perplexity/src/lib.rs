// SPDX-License-Identifier: Apache-2.0
//! Answer engines of Perplexity, through its responses interface: every route searches the web, told the country of
//! the market, and returns its results with its queries and what the answer cost.
//!
//! The preset in `presets/` holds the address, the credential field of the key and the routes with their prices as the
//! supplier's own page gives them. A route key is `perplexity.<route>`.

use ever_pinler_answer_wire::{BuiltIn, provide, with_presets};
use ever_pinler_core::async_trait;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

/// The preset of this plugin.
pub static PRESETS: BuiltIn = BuiltIn::new(&[(
    "perplexity.yaml",
    include_str!("../presets/perplexity.yaml"),
)]);

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Perplexity;

#[async_trait]
impl Plugin for Perplexity {
    fn manifest(&self) -> Manifest {
        let manifest = Manifest::plugin(
            PluginId::from_static("ever.answer.perplexity"),
            "Perplexity answer engines",
            "Asks Perplexity, which searches the web for every answer, told the country, and shows its queries.",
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
        assert_eq!(registration_problems(&Perplexity), Vec::<String>::new());
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        let manifest = Perplexity.manifest();
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
        assert!(!manifest.fake);
        let key = ["perplexity_api_key"];
        assert!(manifest.credentials.is_complete(&key.into_iter().collect()));
        assert_eq!(PRESETS.presets().expect("its preset").len(), 1);
    }
}
