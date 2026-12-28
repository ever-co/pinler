// SPDX-License-Identifier: Apache-2.0
//! Research through SearchApi: where a project stands in the organic results of a search and where a place stands on a
//! map, what the AI answers of Google, ChatGPT and Gemini say, and which phrases Google suggests.
//!
//! Every search is paid for and sent once. A result that leads through a redirect of the search engine has no publisher
//! yet, so the supplier is asked for the address behind it, which costs nothing (see `redirects.rs`).
//!
//! The plugin keeps what the old provider kept: its stored id `searchapi`, the field `apiKey` of its account, and the
//! variable `SEARCHAPI_API_KEY` that gives the whole installation an account.

mod operations;
mod provider;
mod redirects;
mod search;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Answer;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, Verified};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use ever_pinler_plugin_api::{Capability, EnvVar, HostRule, Version};
use ever_pinler_research_provider_api::ResearchProvider;
use ever_pinler_supplier_evidence::key_check;

use crate::provider::SearchApiProvider;
use crate::search::Supplier;

/// The id the old provider was stored under.
pub const STORED_ID: &str = "searchapi";
/// The host every request goes to.
pub const HOST: &str = "www.searchapi.io";
/// The field of the account that holds the key.
pub const KEY_FIELD: &str = "apiKey";
/// The variable that gives the whole installation a key, as the old server read it.
pub const KEY_VARIABLE: &str = "SEARCHAPI_API_KEY";
/// What a person reads when the supplier does not know the saved key.
pub const KEY_REFUSED: &str = "SearchApi did not accept the saved key. Copy the API key from your account at SearchApi and save it.";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct ResearchSearchApi;

#[async_trait]
impl Plugin for ResearchSearchApi {
    fn manifest(&self) -> Manifest {
        let key = CredentialField::secret(KEY_FIELD, "API key").or_variable(KEY_VARIABLE);
        let variable = EnvVar::optional(
            KEY_VARIABLE,
            "The key of SearchApi for the whole installation.",
        );
        Manifest::plugin(
            PluginId::from_static("ever.research.searchapi"),
            "SearchApi",
            "Reads positions in Google's organic results and on its maps, the answers of Google, ChatGPT and Gemini, and suggested phrases through SearchApi.",
            Version::new(0, 1, 0),
        )
        .stored_as(STORED_ID)
        .offers::<dyn ResearchProvider>(operations::offers())
        .credentials(CredentialsSchema::new(vec![key]))
        .env(variable.secret().kept_name())
        .capability(Capability::Http(vec![HostRule::Named(HOST.to_owned())]))
        .capability(Capability::Secrets(vec![KEY_FIELD.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar
            .provide::<dyn ResearchProvider>(|host| Ok(Arc::new(SearchApiProvider::new(host))));
    }

    /// Asks a question of the account that costs no search.
    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        key_check(Supplier::new(&host)?.statistics().await, KEY_REFUSED)
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says_under_the_old_id() {
        assert_eq!(
            registration_problems(&ResearchSearchApi),
            Vec::<String>::new()
        );
        let manifest = ResearchSearchApi.manifest();
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
        assert_eq!(manifest.saved_id(), "searchapi");
        assert!(!manifest.fake);
        assert!(
            manifest
                .credentials
                .is_complete(&[KEY_FIELD].into_iter().collect())
        );
    }
}
