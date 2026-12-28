// SPDX-License-Identifier: Apache-2.0
//! The visits of the customer's own sites at Umami, in its cloud or on an instance of their own.
//!
//! The account holds an API key and the address of Umami when it is not the cloud. A property is one website of the
//! key, from `GET /websites`. The visits of a day come from Umami's ranked figures of that day in UTC
//! (`GET /websites/:id/metrics/expanded`): the visits by entry page, the domains that referred the most visits, and
//! for each of those domains its visits by entry page. What no named domain sent stays without a source: direct visits
//! and those from the domains past the first ones. Umami counts visits here; people, goals and money stay unsaid.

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

pub use self::source::{MOST_ENTRIES, MOST_SOURCES, UmamiSource, referring_host};
pub use self::wire::{BAD_ADDRESS, KEY_REFUSED, SETUP_REFUSED, SITE_GONE};

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.site-source.umami");

/// The account field of the API key.
pub const KEY_FIELD: &str = "apiKey";

/// The account field of the address of an own instance of Umami; empty for the cloud.
pub const ADDRESS_FIELD: &str = "baseUrl";

/// The host of the API of Umami's cloud, used when the account names no address.
pub const CLOUD_HOST: &str = "api.umami.is";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Umami;

#[async_trait]
impl Plugin for Umami {
    fn manifest(&self) -> Manifest {
        let summary =
            "Reads the visits of your sites at Umami, in its cloud or on your own instance.";
        let hosts = vec![
            HostRule::Named(CLOUD_HOST.to_owned()),
            HostRule::InSetting(ADDRESS_FIELD.to_owned()),
        ];
        Manifest::plugin(PLUGIN_ID, "Umami", summary, Version::new(0, 1, 0))
            .provides::<dyn SiteSource>()
            .credentials(credentials())
            .capability(Capability::Http(hosts))
            .capability(Capability::Secrets(vec![KEY_FIELD.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn SiteSource>(|host| Ok(Arc::new(UmamiSource::new(host))));
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        wire::Account::of(host).map(drop)
    }

    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        UmamiSource::new(host).verify().await
    }
}

/// The key, and the address of Umami when it is not the cloud.
fn credentials() -> CredentialsSchema {
    let address =
        "Address of your own Umami, such as https://umami.example.com; empty for Umami Cloud";
    CredentialsSchema::new(vec![
        CredentialField::secret(KEY_FIELD, "API key"),
        CredentialField::plain(ADDRESS_FIELD, address).optional(),
    ])
}
