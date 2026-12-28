// SPDX-License-Identifier: Apache-2.0
//! Signing in with Google.
//!
//! Google is an OpenID Connect issuer at `https://accounts.google.com`. The plugin asks for `openid profile email`, ties
//! every return to its start with a proof key and a nonce, and sends the secret of the installation in the body of the
//! exchange. A person is known by the `sub` of the signed token Google gives, and Google has no address that ends its
//! session.

mod settings;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::PluginId;
use ever_pinler_identity_provider_api::{
    AddressProof, IdentityProvider, Profile, ProviderDescription, Return, ReturnRefused, SignOut,
    Start,
};
use ever_pinler_oidc::{Client, Identity};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use url::Url;

pub use settings::{CLIENT_ID, CLIENT_SECRET, ISSUER};

/// The id of the provider, in the address people come back to and beside every saved connection.
const ID: &str = "google";
/// What it asks the person to agree to.
const SCOPES: [&str; 3] = ["openid", "profile", "email"];
/// The hosts of the addresses Google's discovery document names.
const HOSTS: [&str; 4] = [
    "accounts.google.com",
    "oauth2.googleapis.com",
    "www.googleapis.com",
    "openidconnect.googleapis.com",
];

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Google;

#[async_trait]
impl Plugin for Google {
    fn manifest(&self) -> Manifest {
        let hosts = HOSTS.map(|host| HostRule::Named(host.to_owned()));
        Manifest::plugin(
            PluginId::from_static("ever.identity.google"),
            "Google",
            "Signs people in with their Google account.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn IdentityProvider>()
        .env(EnvVar::optional(
            CLIENT_ID,
            "The client id of this server at Google.",
        ))
        .env(
            EnvVar::optional(CLIENT_SECRET, "The client secret of this server at Google.").secret(),
        )
        .capability(Capability::Http(hosts.to_vec()))
        .capability(Capability::Secrets(vec![CLIENT_SECRET.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn IdentityProvider>(|host| {
            let client = settings::client(host.env())?;
            Ok(Arc::new(GoogleProvider { host, client }))
        });
    }

    /// Set up when the client id and the secret are both there.
    fn configured(&self, host: &HostHandle) -> Answer<()> {
        settings::client(host.env()).map(drop)
    }
}

/// The provider: the client of Google, and the host for the time and the calls.
struct GoogleProvider {
    host: HostHandle,
    client: Client,
}

fn description() -> ProviderDescription {
    ProviderDescription {
        id: ID.to_owned(),
        label: "Google".to_owned(),
        scopes: SCOPES.map(str::to_owned).to_vec(),
        address_proof: AddressProof::Claim,
        opens_accounts: true,
        uses_proof_key: true,
        uses_nonce: true,
        has_registration: false,
    }
}

/// The person at Google, by the `sub` of the signed token.
fn profile(identity: Identity) -> Profile {
    let email = identity.text("email").map(str::to_owned);
    let picture = identity
        .text("picture")
        .and_then(|picture| Url::parse(picture).ok());
    Profile {
        subject: identity.subject().to_owned(),
        email_proven: email.is_some() && identity.email_proven(),
        email,
        name: identity.name(),
        picture,
        tokens: identity.tokens,
    }
}

#[async_trait]
impl IdentityProvider for GoogleProvider {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<ProviderDescription> {
        Ok(description())
    }

    async fn start(&self, _: &Call, start: Start) -> Answer<Url> {
        let http = self.host.http()?;
        let scopes = description().scopes;
        let now = self.host.now();
        self.client
            .start(http.as_ref(), now, &start, &scopes, &[])
            .await
    }

    async fn finish(&self, _: &Call, back: Return) -> Answer<Result<Profile, ReturnRefused>> {
        let http = self.host.http()?;
        let finished = self
            .client
            .finish(http.as_ref(), self.host.now(), &back)
            .await?;
        Ok(finished.map(profile))
    }

    async fn sign_out(&self, _: &Call, sign_out: SignOut) -> Answer<Option<Url>> {
        let http = self.host.http()?;
        let now = self.host.now();
        self.client.sign_out(http.as_ref(), now, &sign_out).await
    }
}
