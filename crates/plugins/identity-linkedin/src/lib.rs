// SPDX-License-Identifier: Apache-2.0
//! Signing in with LinkedIn.
//!
//! LinkedIn is reached over plain OAuth 2.0: the plugin asks for `profile email openid`, sends the secret of the
//! installation in the body of the exchange, and reads who came back from the profile endpoint, without checking a
//! signed token and without a proof key, as the old server did. A person is known by the `sub` of the profile, and the
//! address counts as proven when the profile says so. LinkedIn has no address that ends its session.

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
use serde_json::Value;
use url::Url;

pub use settings::{AUTHORIZATION, CLIENT_ID, CLIENT_SECRET, TOKEN};

/// The id of the provider, in the address people come back to and beside every saved connection.
const ID: &str = "linkedin";
/// What it asks the person to agree to.
const SCOPES: [&str; 3] = ["profile", "email", "openid"];
/// The hosts it calls: the one of the exchange and the one of the profile.
const HOSTS: [&str; 2] = ["www.linkedin.com", "api.linkedin.com"];
/// The profile of the person.
pub const USERINFO: &str = "https://api.linkedin.com/v2/userinfo";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct LinkedIn;

#[async_trait]
impl Plugin for LinkedIn {
    fn manifest(&self) -> Manifest {
        let hosts = HOSTS.map(|host| HostRule::Named(host.to_owned()));
        Manifest::plugin(
            PluginId::from_static("ever.identity.linkedin"),
            "LinkedIn",
            "Signs people in with their LinkedIn account.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn IdentityProvider>()
        .env(EnvVar::optional(
            CLIENT_ID,
            "The client id of this server at LinkedIn.",
        ))
        .env(
            EnvVar::optional(
                CLIENT_SECRET,
                "The client secret of this server at LinkedIn.",
            )
            .secret(),
        )
        .capability(Capability::Http(hosts.to_vec()))
        .capability(Capability::Secrets(vec![CLIENT_SECRET.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn IdentityProvider>(|host| {
            let client = settings::client(host.env())?;
            Ok(Arc::new(LinkedInProvider { host, client }))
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

/// The provider: the client of LinkedIn, and the host for the time and the calls.
struct LinkedInProvider {
    host: HostHandle,
    client: OAuthClient,
}

fn description() -> ProviderDescription {
    ProviderDescription {
        id: ID.to_owned(),
        label: "LinkedIn".to_owned(),
        scopes: SCOPES.map(str::to_owned).to_vec(),
        address_proof: AddressProof::Claim,
        opens_accounts: true,
        uses_proof_key: false,
        uses_nonce: false,
        has_registration: false,
    }
}

/// The profile of a person at LinkedIn.
#[derive(Debug, Deserialize)]
struct UserInfo {
    sub: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    email_verified: Value,
    #[serde(default)]
    picture: Option<String>,
}

fn filled(text: Option<String>) -> Option<String> {
    text.filter(|text| !text.trim().is_empty())
}

/// The person, or nobody when the profile names no one.
fn profile(info: UserInfo, tokens: ProviderTokens) -> Option<Profile> {
    let subject = filled(Some(info.sub))?;
    let email = filled(info.email);
    let says_proven = match info.email_verified {
        Value::Bool(proven) => proven,
        Value::String(proven) => proven == "true",
        _ => false,
    };
    let picture = info.picture.and_then(|url| Url::parse(&url).ok());
    Some(Profile {
        subject,
        email_proven: email.is_some() && says_proven,
        email,
        name: filled(info.name),
        picture,
        tokens,
    })
}

#[async_trait]
impl IdentityProvider for LinkedInProvider {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<ProviderDescription> {
        Ok(description())
    }

    async fn start(&self, _: &Call, start: Start) -> Answer<Url> {
        Ok(self.client.start(&start, &description().scopes))
    }

    /// A profile that cannot be read, or names nobody, brings nobody in.
    async fn finish(&self, _: &Call, back: Return) -> Answer<Result<Profile, ReturnRefused>> {
        let http = self.host.http()?;
        let http = http.as_ref();
        let exchanged = self.client.exchange(http, self.host.now(), &back).await?;
        let tokens = match exchanged {
            Ok(tokens) => tokens,
            Err(refused) => return Ok(Err(refused)),
        };
        let info: Option<UserInfo> = self
            .client
            .read(http, address(USERINFO)?, &tokens.access)
            .await?;
        let found = info.and_then(|info| profile(info, tokens));
        Ok(found.ok_or(ReturnRefused::UnableToGetUserInfo))
    }

    async fn sign_out(&self, _: &Call, _: SignOut) -> Answer<Option<Url>> {
        Ok(None)
    }
}
