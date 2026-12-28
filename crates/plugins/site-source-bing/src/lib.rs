// SPDX-License-Identifier: Apache-2.0
//! The clicks and impressions of the customer's own sites at Bing Webmaster Tools.
//!
//! The account holds an API key. A property is one verified site of the key (`GetUserSites`). Bing gives the figures
//! of a site's top queries per day (`GetQueryStats`) and the pages each query showed (`GetQueryPageStats`), both
//! updated every week, and the clicks and impressions of every query per day (`GetRankAndTrafficStats`), updated
//! every day. The rows of a day are the pages of its top queries, 200 unless the account asks for another number, so
//! a day with more queries is marked cut; its totals come from the daily figures and stay complete. Bing splits
//! neither by country nor by device.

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

pub use self::source::{BingSource, QUERIES_PER_PAGE};
pub use self::wire::{BAD_TOP, KEY_REFUSED, MOST_TOP_QUERIES, SITE_GONE, TOP_QUERIES};

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.site-source.bing");

/// The account field of the API key.
pub const KEY_FIELD: &str = "apiKey";

/// The account field of how many top queries of a day get rows; empty for [`TOP_QUERIES`].
pub const TOP_FIELD: &str = "topQueries";

/// The host of the API.
pub const API_HOST: &str = "ssl.bing.com";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Bing;

#[async_trait]
impl Plugin for Bing {
    fn manifest(&self) -> Manifest {
        let summary = "Reads the clicks and impressions of your sites at Bing Webmaster Tools.";
        let hosts = vec![HostRule::Named(API_HOST.to_owned())];
        Manifest::plugin(
            PLUGIN_ID,
            "Bing Webmaster Tools",
            summary,
            Version::new(0, 1, 0),
        )
        .provides::<dyn SiteSource>()
        .credentials(credentials())
        .capability(Capability::Http(hosts))
        .capability(Capability::Secrets(vec![KEY_FIELD.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn SiteSource>(|host| Ok(Arc::new(BingSource::new(host))));
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        wire::Account::of(host).map(drop)
    }

    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        BingSource::new(host).verify().await
    }
}

/// The key, and how many top queries of a day get rows.
fn credentials() -> CredentialsSchema {
    let top = "Top queries read each day, from 1 to 2,000; empty for 200";
    CredentialsSchema::new(vec![
        CredentialField::secret(KEY_FIELD, "API key"),
        CredentialField::plain(TOP_FIELD, top).optional(),
    ])
}
