// SPDX-License-Identifier: Apache-2.0
//! A form on a site, or a route a site offers to agents, as a way into destinations. A person or their own agent sends
//! the entry. The plugin names `destination.pages@1`, so the site's own page is read by whoever puts it to work.

use std::sync::Arc;

use ever_pinler_core::name::PluginId;
use ever_pinler_destination_api::{DestinationMethod, DestinationPages, Method};
use ever_pinler_destinations::methods::FormMethod;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::{Manifest, Offer};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.destination.web-form");

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct WebForms;

impl Plugin for WebForms {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PLUGIN_ID,
            "Forms on a site",
            "Prepares entries for sites with a form or a route for agents, and looks after the page the site then shows.",
            Version::new(0, 1, 0),
        )
        .offers::<dyn DestinationMethod>(vec![
            Offer::new(
                Method::WebForm.as_str(),
                "Prepares the entry for a form, which a person sends.",
            ),
            Offer::new(
                Method::AgentApi.as_str(),
                "Prepares the entry for a route the site offers to agents.",
            ),
        ])
        .uses::<dyn DestinationPages>()
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn DestinationMethod>(|_| Ok(Arc::new(FormMethod)));
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says() {
        assert_eq!(registration_problems(&WebForms), Vec::<String>::new());
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        let manifest = WebForms.manifest();
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    }
}
