// SPDX-License-Identifier: Apache-2.0
//! What Google counted for the sites of a workspace: the clicks and impressions of Search Console, and the visits of
//! Google Analytics 4. Each is a plugin of its own with an account of its own, under the ids `search-console` and
//! `google-analytics` that saved work names.
//!
//! An account names the domain it is for, one property at Google, and either a sign-in that lasts (a refresh token with
//! the id and the secret of the client it was given to) or an access token that ends within the hour. A sign-in that
//! lasts comes first. The property has to cover the site of the project, so nobody reads figures of another site.
//!
//! Reading costs nothing. The figures of a run come in pages of 500 rows, 5,000 at most.
//!
//! The same account is a source of the site's own data: its sign-in lists the properties a person takes one from for each
//! project, and gives their figures day by day.

mod account;
mod performance;
mod property;
mod provider;
mod remarks;
mod report;
mod source;
mod token;
mod traffic;
mod wire;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, CallError, Contract, ContractRef};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::{Manifest, Offer};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, Verified};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema, Field};
use ever_pinler_plugin_api::{Capability, HostRule, Version};
use ever_pinler_research_provider_api::ResearchProvider;
use ever_pinler_site_source_api::SiteSource;

use crate::account::{Account, NO_SIGN_IN, sign_in};
use crate::provider::GoogleProvider;
use crate::source::GoogleSource;
pub use crate::source::{ROWS_PER_PAGE, VISITS_PER_PAGE};

/// The field of the account that names the domain it is for.
pub const DOMAIN_FIELD: &str = "domain";
/// The field of the account that names the property at Search Console.
pub const SITE_FIELD: &str = "siteUrl";
/// The field of the account that names the property at Google Analytics.
pub const PROPERTY_FIELD: &str = "propertyId";
/// The field of the account that holds a token for the next hour.
pub const ACCESS_FIELD: &str = "accessToken";
/// The field of the account that names the client a lasting sign-in was given to.
pub const CLIENT_FIELD: &str = "clientId";
/// The field of the account that holds the secret of that client.
pub const CLIENT_SECRET_FIELD: &str = "clientSecret";
/// The field of the account that holds the lasting sign-in.
pub const REFRESH_FIELD: &str = "refreshToken";

/// The host that gives access tokens.
pub const TOKEN_HOST: &str = "oauth2.googleapis.com";
/// The host that says what the index knows of a page.
pub const INSPECTION_HOST: &str = "searchconsole.googleapis.com";
/// The host that lists the properties of Google Analytics.
pub const ADMIN_HOST: &str = "analyticsadmin.googleapis.com";

pub(crate) const START: &str = "Start date (YYYY-MM-DD)";
pub(crate) const END: &str = "End date (YYYY-MM-DD)";

/// The fields of each kind of sign-in.
const SIGN_INS: [&[&str]; 2] = [
    &[ACCESS_FIELD],
    &[CLIENT_FIELD, CLIENT_SECRET_FIELD, REFRESH_FIELD],
];

/// One of the two suppliers, as a plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Google {
    /// Google Search Console.
    SearchConsole,
    /// Google Analytics 4.
    Analytics,
}

impl Google {
    /// Both, in the order people see them.
    pub const ALL: [Self; 2] = [Self::SearchConsole, Self::Analytics];

    /// The id saved work names it by.
    #[must_use]
    pub const fn stored_id(self) -> &'static str {
        match self {
            Self::SearchConsole => "search-console",
            Self::Analytics => "google-analytics",
        }
    }

    /// The host that has its figures.
    #[must_use]
    pub const fn host(self) -> &'static str {
        match self {
            Self::SearchConsole => "www.googleapis.com",
            Self::Analytics => "analyticsdata.googleapis.com",
        }
    }

    /// The host that has the rest: the index, or the list of properties.
    const fn second_host(self) -> &'static str {
        match self {
            Self::SearchConsole => INSPECTION_HOST,
            Self::Analytics => ADMIN_HOST,
        }
    }

    /// The one kind of research it has.
    pub(crate) const fn operation(self) -> &'static str {
        match self {
            Self::SearchConsole => "performance",
            Self::Analytics => "traffic",
        }
    }

    fn plugin_id(self) -> PluginId {
        match self {
            Self::SearchConsole => PluginId::from_static("ever.research.search-console"),
            Self::Analytics => PluginId::from_static("ever.research.google-analytics"),
        }
    }

    pub(crate) const fn title(self) -> &'static str {
        match self {
            Self::SearchConsole => "Google Search Console",
            Self::Analytics => "Google Analytics 4",
        }
    }

    const fn summary(self) -> &'static str {
        match self {
            Self::SearchConsole => {
                "Reads the clicks and impressions Google counted for your site, by query and page."
            }
            Self::Analytics => "Reads the sessions and active users of your landing pages.",
        }
    }

    fn property_field(self) -> CredentialField {
        match self {
            Self::SearchConsole => CredentialField::plain(SITE_FIELD, "Search Console property"),
            Self::Analytics => CredentialField::plain(PROPERTY_FIELD, "GA4 property ID"),
        }
    }

    fn offer(self) -> Offer {
        let description = match self {
            Self::SearchConsole => "Read Google clicks and impressions by query and page.",
            Self::Analytics => "Read landing page sessions and active users.",
        };
        Offer::new(self.operation(), description).fields(vec![
            Field::text("startDate", START).required(),
            Field::text("endDate", END).required(),
        ])
    }

    fn credentials(self) -> CredentialsSchema {
        CredentialsSchema::new(vec![
            CredentialField::plain(DOMAIN_FIELD, "Project domain"),
            self.property_field(),
            CredentialField::secret(ACCESS_FIELD, "Temporary access token").optional(),
            CredentialField::plain(CLIENT_FIELD, "OAuth client ID").optional(),
            CredentialField::secret(CLIENT_SECRET_FIELD, "OAuth client secret").optional(),
            CredentialField::secret(REFRESH_FIELD, "OAuth refresh token").optional(),
        ])
        .or_enough(SIGN_INS[0])
        .or_enough(SIGN_INS[1])
    }
}

#[async_trait]
impl Plugin for Google {
    fn manifest(&self) -> Manifest {
        let secrets = [ACCESS_FIELD, CLIENT_SECRET_FIELD, REFRESH_FIELD];
        let hosts = [TOKEN_HOST, self.host(), self.second_host()];
        Manifest::plugin(
            self.plugin_id(),
            self.title(),
            self.summary(),
            Version::new(0, 1, 0),
        )
        .stored_as(self.stored_id())
        .offers::<dyn ResearchProvider>(vec![self.offer()])
        .provides::<dyn SiteSource>()
        .enough_for::<dyn SiteSource>(&SIGN_INS)
        .credentials(self.credentials())
        .answers_configured()
        .capability(Capability::Http(
            hosts.map(|host| HostRule::Named(host.to_owned())).to_vec(),
        ))
        .capability(Capability::Secrets(secrets.map(str::to_owned).to_vec()))
    }

    fn register(&self, registrar: &mut Registrar) {
        let google = *self;
        registrar.provide::<dyn ResearchProvider>(move |host| {
            Ok(Arc::new(GoogleProvider::new(google, host)))
        });
        registrar
            .provide::<dyn SiteSource>(move |host| Ok(Arc::new(GoogleSource::new(google, host))));
    }

    /// The property has to cover the domain the account is for, and there has to be a way to an access token.
    fn configured(&self, host: &HostHandle) -> Answer<()> {
        Account::of(*self, host)?.is_whole()
    }

    /// A project takes its property from the list the sign-in reads, so the sign-in is enough for its days.
    fn configured_for(&self, contract: &ContractRef, host: &HostHandle) -> Answer<()> {
        if *contract != <dyn SiteSource as Contract>::CONTRACT {
            return self.configured(host);
        }
        let sign_in = sign_in(host).map(drop);
        sign_in.ok_or_else(|| CallError::halt("not_configured", NO_SIGN_IN))
    }

    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        GoogleSource::new(*self, host).verify().await
    }
}
