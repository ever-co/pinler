// SPDX-License-Identifier: Apache-2.0
//! Answer engines behind the chat interface many suppliers share: hosted suppliers, a router, makers of models in
//! China, and a server the workspace runs itself.
//!
//! Each supplier is one preset in `presets/`, a YAML file with its address, the credential field of its key and the
//! routes it serves with their prices as the supplier's own page gives them. A workspace fills in the keys of the
//! suppliers it uses; the routes of those suppliers are its engines. A route key is `<preset>.<route>`.

use ever_pinler_answer_wire::{BuiltIn, provide, with_presets};
use ever_pinler_core::async_trait;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

/// The presets of this plugin: the name of each file and its text. A supplier is one file and its line here.
pub static PRESETS: BuiltIn = BuiltIn::new(&[
    ("deepseek.yaml", include_str!("../presets/deepseek.yaml")),
    ("doubao.yaml", include_str!("../presets/doubao.yaml")),
    ("glm.yaml", include_str!("../presets/glm.yaml")),
    ("kimi.yaml", include_str!("../presets/kimi.yaml")),
    ("local.yaml", include_str!("../presets/local.yaml")),
    ("openai.yaml", include_str!("../presets/openai.yaml")),
    (
        "openrouter.yaml",
        include_str!("../presets/openrouter.yaml"),
    ),
    ("qwen.yaml", include_str!("../presets/qwen.yaml")),
]);

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct OpenAiCompatible;

#[async_trait]
impl Plugin for OpenAiCompatible {
    fn manifest(&self) -> Manifest {
        let manifest = Manifest::plugin(
            PluginId::from_static("ever.answer.openai-compatible"),
            "Chat answer engines",
            "Asks hosted suppliers, a router, makers of models in China or a server of your own, through the chat interface they share.",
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
    use std::collections::BTreeSet;

    use ever_pinler_core::capability::{Capability, HostRule};
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says() {
        assert_eq!(
            registration_problems(&OpenAiCompatible),
            Vec::<String>::new()
        );
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        let manifest = OpenAiCompatible.manifest();
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
        assert!(!manifest.fake);
    }

    #[test]
    fn every_preset_file_is_read_and_holds() {
        let presets = PRESETS.presets().expect("the presets of this crate");
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/presets");
        let files: BTreeSet<String> = std::fs::read_dir(folder)
            .expect("the folder of presets")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        let listed: BTreeSet<String> = PRESETS.names().map(str::to_owned).collect();
        assert_eq!(
            files, listed,
            "every file of presets/ is listed, and only those"
        );
        assert_eq!(presets.len(), listed.len());
    }

    #[test]
    fn one_key_is_enough_for_its_supplier() {
        let manifest = OpenAiCompatible.manifest();
        let filled = |names: &[&str]| {
            manifest
                .credentials
                .is_complete(&names.iter().copied().collect())
        };
        assert!(filled(&["deepseek_api_key"]));
        assert!(filled(&["local_address", "local_models"]));
        assert!(!filled(&["local_api_key"]));
        assert!(!filled(&[]));
        let hosts = manifest
            .capabilities
            .iter()
            .find_map(|capability| match capability {
                Capability::Http(rules) => Some(rules.clone()),
                _ => None,
            });
        let rules = hosts.expect("the hosts it reaches");
        assert!(rules.contains(&HostRule::Named("api.deepseek.com".to_owned())));
        assert!(rules.contains(&HostRule::InSetting("local_address".to_owned())));
    }
}
