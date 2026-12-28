// SPDX-License-Identifier: Apache-2.0
//! Research through SerpApi: where a project stands in the organic results of a search, what Google's AI answers say,
//! which phrases Google suggests, and the sources of an article: videos, news stories, and what a video says.
//!
//! Every search is paid for when it arrives, so it is sent once. When its answer is not there yet, or is lost on the way,
//! the archive of the supplier is asked for that one search, so nothing is searched twice (see `search.rs`).
//!
//! The plugin keeps what the old provider kept: its stored id `serpapi`, the field `apiKey` of its account, and the
//! variable `SERPAPI_KEY` that gives the whole installation an account.

mod operations;
mod provider;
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

use crate::provider::SerpApiProvider;

/// The id the old provider was stored under.
pub const STORED_ID: &str = "serpapi";
/// The host every search goes to.
pub const HOST: &str = "serpapi.com";
/// The field of the account that holds the key.
pub const KEY_FIELD: &str = "apiKey";
/// The variable that gives the whole installation a key, as the old server read it.
pub const KEY_VARIABLE: &str = "SERPAPI_KEY";
/// What a person reads when the supplier does not know the saved key.
pub const KEY_REFUSED: &str = "SerpApi did not accept the saved key. Copy your private API key from your account page at SerpApi and save it.";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct ResearchSerpApi;

#[async_trait]
impl Plugin for ResearchSerpApi {
    fn manifest(&self) -> Manifest {
        let key = CredentialField::secret(KEY_FIELD, "API key").or_variable(KEY_VARIABLE);
        let variable = EnvVar::optional(
            KEY_VARIABLE,
            "The key of SerpApi for the whole installation.",
        );
        let hosts =
            [HOST, ever_pinler_video_lookup::HOST].map(|host| HostRule::Named(host.to_owned()));
        Manifest::plugin(
            PluginId::from_static("ever.research.serpapi"),
            "SerpApi",
            "Reads positions in Google's organic results, Google's AI answers, suggested phrases, videos, news and captions through SerpApi.",
            Version::new(0, 1, 0),
        )
        .stored_as(STORED_ID)
        .offers::<dyn ResearchProvider>(operations::offers())
        .credentials(CredentialsSchema::new(vec![key]))
        .env(variable.secret().kept_name())
        .capability(Capability::Http(hosts.to_vec()))
        .capability(Capability::Secrets(vec![KEY_FIELD.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn ResearchProvider>(|host| Ok(Arc::new(SerpApiProvider::new(host))));
    }

    /// Asks a question of the account that costs no search.
    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        key_check(search::account(&host).await, KEY_REFUSED)
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says_under_the_old_id() {
        assert_eq!(
            registration_problems(&ResearchSerpApi),
            Vec::<String>::new()
        );
        let manifest = ResearchSerpApi.manifest();
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
        assert_eq!(manifest.saved_id(), "serpapi");
        assert!(!manifest.fake);
        assert!(
            manifest
                .credentials
                .is_complete(&[KEY_FIELD].into_iter().collect())
        );
    }
}
