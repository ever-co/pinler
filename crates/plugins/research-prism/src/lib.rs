// SPDX-License-Identifier: Apache-2.0
//! Research through the two Prism gateways: which businesses a place has, and what people discuss in forums. Each is a
//! plugin of its own with a key of its own.
//!
//! A gateway stands at an address the operator got with the contract, so only the variables of the installation name
//! it: `PRISM_PLACES_API_ORIGIN` and `PRISM_FORUMS_API_ORIGIN`. A workspace brings a key and never an address (see
//! `origin.rs`). Each run is one paid request, sent once.
//!
//! The plugins keep what the old providers kept: the stored ids `prism-places` and `prism-forums`, the field `apiKey`,
//! and the variables `PRISM_PLACES_API_KEY` and `PRISM_FORUMS_API_KEY` that give the whole installation an account.

mod origin;
mod page;
mod provider;
mod rows;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use ever_pinler_plugin_api::{Capability, EnvVar, HostRule, Version};
use ever_pinler_research_provider_api::ResearchProvider;

use crate::provider::PrismProvider;

/// The field of the account that holds the key.
pub const KEY_FIELD: &str = "apiKey";

/// One of the gateways, as a plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrismGateway {
    /// Businesses in a place.
    Places,
    /// Discussions in forums.
    Forums,
}

/// What is known about a gateway before it is asked.
pub(crate) struct Gateway {
    /// The id its old provider was stored under.
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    pub(crate) operation: &'static str,
    pub(crate) description: &'static str,
    pub(crate) path: &'static str,
    pub(crate) key_variable: &'static str,
    pub(crate) origin_variable: &'static str,
    /// The member of an answer that says where the next page starts.
    pub(crate) continuation: &'static str,
    summary: &'static str,
}

impl PrismGateway {
    /// Both of them.
    pub const ALL: [Self; 2] = [Self::Places, Self::Forums];

    pub(crate) const fn known(self) -> Gateway {
        match self {
            Self::Places => Gateway {
                id: "prism-places",
                name: "Prism Places",
                operation: "places",
                description: "Inspect businesses, websites, locations and review counts returned for a local query.",
                path: "/v1/places/search",
                key_variable: "PRISM_PLACES_API_KEY",
                origin_variable: "PRISM_PLACES_API_ORIGIN",
                continuation: "next_page",
                summary: "Reads the businesses of a place, with their websites, positions and reviews, through the operator's Prism gateway.",
            },
            Self::Forums => Gateway {
                id: "prism-forums",
                name: "Prism Forums",
                operation: "discussions",
                description: "Research recent community discussions, observed wording and engagement for a topic.",
                path: "/v1/posts/search",
                key_variable: "PRISM_FORUMS_API_KEY",
                origin_variable: "PRISM_FORUMS_API_ORIGIN",
                continuation: "after",
                summary: "Reads the newest discussions about a topic in forums, through the operator's Prism gateway.",
            },
        }
    }

    fn plugin_id(self) -> PluginId {
        match self {
            Self::Places => PluginId::from_static("ever.research.prism-places"),
            Self::Forums => PluginId::from_static("ever.research.prism-forums"),
        }
    }
}

#[async_trait]
impl Plugin for PrismGateway {
    fn manifest(&self) -> Manifest {
        let gateway = self.known();
        let key =
            CredentialField::secret(KEY_FIELD, "Gateway API key").or_variable(gateway.key_variable);
        let about_key = format!("The key of {} for the whole installation.", gateway.name);
        let about_origin = format!(
            "The https address of the {} gateway, without a path. Without it nobody can use the gateway.",
            gateway.name
        );
        Manifest::plugin(
            self.plugin_id(),
            gateway.name,
            gateway.summary,
            Version::new(0, 1, 0),
        )
        .stored_as(gateway.id)
        .offers::<dyn ResearchProvider>(vec![page::offer(*self)])
        .credentials(CredentialsSchema::new(vec![key]))
        .env(
            EnvVar::optional(gateway.key_variable, about_key)
                .secret()
                .kept_name(),
        )
        .env(EnvVar::optional(gateway.origin_variable, about_origin).kept_name())
        .capability(Capability::Http(vec![HostRule::InSetting(
            gateway.origin_variable.to_owned(),
        )]))
        .capability(Capability::Secrets(vec![KEY_FIELD.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        let gateway = *self;
        registrar.provide::<dyn ResearchProvider>(move |host| {
            Ok(Arc::new(PrismProvider::new(gateway, host)))
        });
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn each_registers_what_its_manifest_says_under_the_old_id() {
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        for gateway in PrismGateway::ALL {
            assert_eq!(registration_problems(&gateway), Vec::<String>::new());
            let manifest = gateway.manifest();
            assert_eq!(manifest.problems(&platform), Vec::<String>::new());
            assert_eq!(manifest.saved_id(), gateway.known().id);
            assert!(!manifest.fake);
        }
    }
}
