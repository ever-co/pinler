// SPDX-License-Identifier: Apache-2.0
//! Signing in with GitHub.
//!
//! GitHub speaks plain OAuth 2.0. The plugin asks for `read:user user:email`, ties every return to its start with a
//! proof key, and sends the secret of the installation in the body of the exchange. A person is known by the number of their
//! account. Their address is the one of their profile, else the primary one of their address list, and it counts as
//! proven when its entry in that list says so. GitHub has no address that ends its session.

mod settings;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::PluginId;
use ever_pinler_identity_provider_api::{
    AddressProof, IdentityProvider, Profile, ProviderDescription, ProviderTokens, Return,
    ReturnRefused, SignOut, Start,
};
use ever_pinler_oidc::OAuthClient;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use serde::Deserialize;
use url::Url;

pub use settings::{AUTHORIZATION, CLIENT_ID, CLIENT_SECRET, TOKEN};

/// The id of the provider, in the address people come back to and beside every saved connection.
const ID: &str = "github";
/// What it asks the person to agree to.
const SCOPES: [&str; 2] = ["read:user", "user:email"];
/// The hosts it calls: the one of the exchange and the one of the profile.
const HOSTS: [&str; 2] = ["github.com", "api.github.com"];
/// The profile of the person.
pub const USER: &str = "https://api.github.com/user";
/// The addresses of the person, with which one is primary and which ones GitHub has proven.
pub const EMAILS: &str = "https://api.github.com/user/emails";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct GitHub;

#[async_trait]
impl Plugin for GitHub {
    fn manifest(&self) -> Manifest {
        let hosts = HOSTS.map(|host| HostRule::Named(host.to_owned()));
        Manifest::plugin(
            PluginId::from_static("ever.identity.github"),
            "GitHub",
            "Signs people in with their GitHub account.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn IdentityProvider>()
        .env(EnvVar::optional(
            CLIENT_ID,
            "The client id of this server at GitHub.",
        ))
        .env(
            EnvVar::optional(CLIENT_SECRET, "The client secret of this server at GitHub.").secret(),
        )
        .capability(Capability::Http(hosts.to_vec()))
        .capability(Capability::Secrets(vec![CLIENT_SECRET.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn IdentityProvider>(|host| {
            let client = settings::client(host.env())?;
            Ok(Arc::new(GitHubProvider { host, client }))
        });
    }

    /// Set up when the client id and the secret are both there.
    fn configured(&self, host: &HostHandle) -> Answer<()> {
        settings::client(host.env()).map(drop)
    }
}

/// An address the plugin knows by heart.
pub(crate) fn address(text: &str) -> Answer<Url> {
    let parsed = Url::parse(text);
    parsed.map_err(|_| CallError::halt("not_set_up", format!("{text} is no address")))
}

/// The provider: the client of GitHub, and the host for the time and the calls.
struct GitHubProvider {
    host: HostHandle,
    client: OAuthClient,
}

fn description() -> ProviderDescription {
    ProviderDescription {
        id: ID.to_owned(),
        label: "GitHub".to_owned(),
        scopes: SCOPES.map(str::to_owned).to_vec(),
        address_proof: AddressProof::AddressList,
        opens_accounts: true,
        uses_proof_key: true,
        uses_nonce: false,
        has_registration: false,
    }
}

/// The profile of a person at GitHub.
#[derive(Debug, Deserialize)]
struct Account {
    id: u64,
    #[serde(default)]
    login: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    avatar_url: Option<String>,
}

/// One entry of the address list of a person.
#[derive(Debug, Deserialize)]
struct Entry {
    email: String,
    #[serde(default)]
    primary: bool,
    #[serde(default)]
    verified: bool,
}

fn filled(text: Option<String>) -> Option<String> {
    text.filter(|text| !text.trim().is_empty())
}

/// The address of the profile, else the primary one of the list, else its first one.
fn address_of(account_email: Option<String>, list: &[Entry]) -> Option<String> {
    if let Some(email) = filled(account_email) {
        return Some(email);
    }
    let primary = list.iter().find(|entry| entry.primary);
    let chosen = primary.or_else(|| list.first());
    chosen.map(|entry| entry.email.clone())
}

/// The person, with the address proven when the first entry of the list with that address says so.
fn profile(account: Account, list: &[Entry], tokens: ProviderTokens) -> Profile {
    let email = address_of(account.email, list);
    let entry = email
        .as_ref()
        .and_then(|email| list.iter().find(|entry| entry.email == *email));
    let email_proven = entry.is_some_and(|entry| entry.verified);
    let picture = account.avatar_url.and_then(|url| Url::parse(&url).ok());
    Profile {
        subject: account.id.to_string(),
        email,
        email_proven,
        name: filled(account.name).or_else(|| filled(account.login)),
        picture,
        tokens,
    }
}

#[async_trait]
impl IdentityProvider for GitHubProvider {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<ProviderDescription> {
        Ok(description())
    }

    async fn start(&self, _: &Call, start: Start) -> Answer<Url> {
        Ok(self.client.start(&start, &description().scopes))
    }

    /// A profile that cannot be read brings nobody in. An address list that cannot be read leaves the address of the
    /// profile, unproven.
    async fn finish(&self, _: &Call, back: Return) -> Answer<Result<Profile, ReturnRefused>> {
        let http = self.host.http()?;
        let http = http.as_ref();
        let exchanged = self.client.exchange(http, self.host.now(), &back).await?;
        let tokens = match exchanged {
            Ok(tokens) => tokens,
            Err(refused) => return Ok(Err(refused)),
        };
        let account: Option<Account> = self
            .client
            .read(http, address(USER)?, &tokens.access)
            .await?;
        let Some(account) = account else {
            return Ok(Err(ReturnRefused::UnableToGetUserInfo));
        };
        let listed = self
            .client
            .read(http, address(EMAILS)?, &tokens.access)
            .await;
        let list: Vec<Entry> = listed.ok().flatten().unwrap_or_default();
        Ok(Ok(profile(account, &list, tokens)))
    }

    async fn sign_out(&self, _: &Call, _: SignOut) -> Answer<Option<Url>> {
        Ok(None)
    }
}
