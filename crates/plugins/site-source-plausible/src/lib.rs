// SPDX-License-Identifier: Apache-2.0
//! The visits of the customer's own sites at Plausible, in the cloud or on an instance of their own.
//!
//! The account holds a Stats API key and, for an own instance, its address. The properties are the sites the key reads
//! (`GET /api/v1/sites`). The visits of a day come from the Stats API (`POST /api/v2/query`), by entry page, by the
//! channel Plausible gives and by referrer, whose host is where the visits came from. Plausible counts visits and
//! visitors; it gives no money here, so those measures stay unsaid.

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

pub use self::source::{PlausibleSource, VISITS_PAGE, referrer_host};
pub use self::wire::{BAD_ADDRESS, KEY_REFUSED, PLAN_REFUSED};

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.site-source.plausible");

/// The account field of the Stats API key.
pub const KEY_FIELD: &str = "apiKey";

/// The account field of the address of an own instance; empty for Plausible's cloud.
pub const ADDRESS_FIELD: &str = "baseUrl";

/// The host of Plausible's cloud.
pub const CLOUD_HOST: &str = "plausible.io";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Plausible;

#[async_trait]
impl Plugin for Plausible {
    fn manifest(&self) -> Manifest {
        let summary =
            "Reads the visits of your sites at Plausible, in the cloud or on your own instance.";
        let hosts = vec![
            HostRule::Named(CLOUD_HOST.to_owned()),
            HostRule::InSetting(ADDRESS_FIELD.to_owned()),
        ];
        Manifest::plugin(PLUGIN_ID, "Plausible", summary, Version::new(0, 1, 0))
            .provides::<dyn SiteSource>()
            .credentials(credentials())
            .capability(Capability::Http(hosts))
            .capability(Capability::Secrets(vec![KEY_FIELD.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn SiteSource>(|host| Ok(Arc::new(PlausibleSource::new(host))));
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        wire::Account::of(host).map(drop)
    }

    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        PlausibleSource::new(host).verify().await
    }
}

/// The key, and the address of an own instance.
fn credentials() -> CredentialsSchema {
    let address = "Address of your own Plausible instance, empty for Plausible Cloud";
    CredentialsSchema::new(vec![
        CredentialField::secret(KEY_FIELD, "Stats API key"),
        CredentialField::plain(ADDRESS_FIELD, address).optional(),
    ])
}
