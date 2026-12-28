// SPDX-License-Identifier: Apache-2.0
//! The visits of the customer's own sites at PostHog, in its US or EU cloud or on an instance of their own.
//!
//! The account holds a personal API key that may read projects and run queries, and the address of PostHog when it is
//! not the US cloud. A property is one site of a project: the projects come from `GET /api/projects/`, and the sites of
//! each from the hosts of its page views in the last 30 days. The visits of a day come from one query of the sessions
//! that started on the site that day (`POST /api/projects/:id/query/`), by entry page, by the channel PostHog gives and
//! by the domain that referred them. PostHog counts sessions here; people, goals and money stay unsaid.

mod source;
mod wire;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::Answer;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, Verified};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use ever_pinler_site_source_api::SiteSource;

pub use self::source::{MOST_ROWS, PostHogSource, property_id, referring_host};
pub use self::wire::{BAD_ADDRESS, KEY_REFUSED, SCOPE_REFUSED};

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.site-source.posthog");

/// The account field of the personal API key.
pub const KEY_FIELD: &str = "apiKey";

/// The account field of the address of PostHog: the EU cloud or an own instance; empty for the US cloud.
pub const ADDRESS_FIELD: &str = "baseUrl";

/// The host of PostHog's US cloud, used when the account names no address.
pub const US_CLOUD_HOST: &str = "us.posthog.com";

/// The host of PostHog's EU cloud.
pub const EU_CLOUD_HOST: &str = "eu.posthog.com";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct PostHog;

#[async_trait]
impl Plugin for PostHog {
    fn manifest(&self) -> Manifest {
        let summary = "Reads the visits of your sites at PostHog, in its US or EU cloud or on your own instance.";
        let hosts = vec![
            HostRule::Named(US_CLOUD_HOST.to_owned()),
            HostRule::Named(EU_CLOUD_HOST.to_owned()),
            HostRule::InSetting(ADDRESS_FIELD.to_owned()),
        ];
        Manifest::plugin(PLUGIN_ID, "PostHog", summary, Version::new(0, 1, 0))
            .provides::<dyn SiteSource>()
            .credentials(credentials())
            .capability(Capability::Http(hosts))
            .capability(Capability::Secrets(vec![KEY_FIELD.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn SiteSource>(|host| Ok(Arc::new(PostHogSource::new(host))));
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        wire::Account::of(host).map(drop)
    }

    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        PostHogSource::new(host).verify().await
    }
}

/// The key, and the address of PostHog when it is not the US cloud.
fn credentials() -> CredentialsSchema {
    let address = "Address of PostHog: https://eu.posthog.com for the EU cloud, or your own instance; empty for the US cloud";
    CredentialsSchema::new(vec![
        CredentialField::secret(KEY_FIELD, "Personal API key"),
        CredentialField::plain(ADDRESS_FIELD, address).optional(),
    ])
}
