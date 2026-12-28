// SPDX-License-Identifier: Apache-2.0
//! The official registry of servers for the model context protocol as a way into destinations. It reads one address of
//! the registry and publishes nothing. `PINLER_MCP_REGISTRY_URL` points it at another registry or a stand-in.

use std::sync::Arc;

use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::PluginId;
use ever_pinler_destination_api::{DestinationMethod, Method};
use ever_pinler_destinations::methods::{REGISTRY_URL, RegistryMethod};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::{Manifest, Offer};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::{Capability, HostRule};

/// The host of the official registry.
const HOST: &str = "registry.modelcontextprotocol.io";

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.destination.mcp-registry");

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct McpRegistry;

impl Plugin for McpRegistry {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PLUGIN_ID,
            "Registry of MCP servers",
            "Looks a server up in the official registry of servers. The maker's own agent publishes it.",
            Version::new(0, 1, 0),
        )
        .offers::<dyn DestinationMethod>(vec![
            Offer::new(
                Method::RegistryApi.as_str(),
                "Prepares the entry of a server, which its maker publishes.",
            ),
        ])
        .env(EnvVar::optional(
            REGISTRY_URL,
            "Another registry of servers to read; the official one when empty.",
        ))
        .capability(Capability::Http(vec![
            HostRule::Named(HOST.to_owned()),
            HostRule::InSetting(REGISTRY_URL.to_owned()),
        ]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn DestinationMethod>(|host| {
            let address = host.env().get(REGISTRY_URL).unwrap_or_default();
            Ok(Arc::new(RegistryMethod::at(address)))
        });
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says() {
        assert_eq!(registration_problems(&McpRegistry), Vec::<String>::new());
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        let manifest = McpRegistry.manifest();
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    }
}
