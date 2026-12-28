// SPDX-License-Identifier: Apache-2.0
//! Lists on GitHub as a way into destinations: a line in a list, a file for every entry, or an issue. It names
//! `source.control@1` and nothing else, so the account, the network and the approval stay with whoever puts it to work.

use std::sync::Arc;

use ever_pinler_core::name::PluginId;
use ever_pinler_destination_api::{DestinationMethod, Method};
use ever_pinler_destinations::methods::GithubMethod;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::{Manifest, Offer};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_source_control_api::SourceControl;

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.destination.github");

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct GitHubLists;

impl Plugin for GitHubLists {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PLUGIN_ID,
            "Lists on GitHub",
            "Prepares entries for lists on GitHub, and opens the pull requests and issues a person approves.",
            Version::new(0, 1, 0),
        )
        .offers::<dyn DestinationMethod>(vec![
            Offer::new(
                Method::GithubPullRequest.as_str(),
                "Opens a pull request that adds the entry to the list.",
            ),
            Offer::new(
                Method::GithubIssue.as_str(),
                "Opens an issue that asks the list to add the entry.",
            ),
        ])
        .uses::<dyn SourceControl>()
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn DestinationMethod>(|_| Ok(Arc::new(GithubMethod)));
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says() {
        assert_eq!(registration_problems(&GitHubLists), Vec::<String>::new());
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        let manifest = GitHubLists.manifest();
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
    }
}
