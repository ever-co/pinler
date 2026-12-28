// SPDX-License-Identifier: Apache-2.0
//! The visits of the customer's own sites at Matomo, on Matomo Cloud or on an instance of their own.
//!
//! The account holds the address of Matomo and a token of a user who may view the sites. Every call goes to
//! `index.php` of the Reporting API, with the token in the body of a POST so it never stands in an address. A property
//! is one site the token may view (`SitesManager.getSitesWithAtLeastViewAccess`). The visits of a day come from the
//! visits log of that day in the site's own time zone (`Live.getLastVisitsDetails`), a page of visits at a time: each
//! visit counts for its entry page, the type of its referrer in Matomo's words and the host that referred it, with its
//! goal conversions and the revenue of its goals and orders. People are not counted.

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

pub use self::source::{MatomoSource, VISITS_PAGE, channel_words, referring_host};
pub use self::wire::{BAD_ADDRESS, KEY_REFUSED, LOG_OFF, SITE_GONE};

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.site-source.matomo");

/// The account field of the token.
pub const KEY_FIELD: &str = "tokenAuth";

/// The account field of the address of Matomo.
pub const ADDRESS_FIELD: &str = "baseUrl";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Matomo;

#[async_trait]
impl Plugin for Matomo {
    fn manifest(&self) -> Manifest {
        let summary =
            "Reads the visits of your sites at Matomo, on Matomo Cloud or your own instance.";
        let hosts = vec![HostRule::InSetting(ADDRESS_FIELD.to_owned())];
        Manifest::plugin(PLUGIN_ID, "Matomo", summary, Version::new(0, 1, 0))
            .provides::<dyn SiteSource>()
            .credentials(credentials())
            .capability(Capability::Http(hosts))
            .capability(Capability::Secrets(vec![KEY_FIELD.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn SiteSource>(|host| Ok(Arc::new(MatomoSource::new(host))));
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        wire::Account::of(host).map(drop)
    }

    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        MatomoSource::new(host).verify().await
    }
}

/// The address of Matomo and the token.
fn credentials() -> CredentialsSchema {
    let address = "Address of your Matomo, such as https://example.matomo.cloud";
    CredentialsSchema::new(vec![
        CredentialField::plain(ADDRESS_FIELD, address),
        CredentialField::secret(KEY_FIELD, "Auth token"),
    ])
}
