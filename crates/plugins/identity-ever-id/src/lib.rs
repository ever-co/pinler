// SPDX-License-Identifier: Apache-2.0
//! Signing in with Ever ID.
//!
//! Ever ID is an OpenID Connect issuer at the address the operator names. The plugin asks for `openid profile email`,
//! ties every return to its start with a proof key and a nonce, sends the secret of the installation in the header, and
//! opens the registration form of Ever ID for somebody who wants a new account there. A person is known by the SHA-256 of
//! the issuer and their `sub` together, so an account at one issuer is never taken for one at another.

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
use sha2::{Digest as _, Sha256};
use url::Url;

pub use settings::{CLIENT_ID, CLIENT_SECRET, ISSUER};

/// The id of the provider, in the address people come back to and beside every saved connection.
const ID: &str = "ever-id";
/// What it asks the person to agree to.
const SCOPES: [&str; 3] = ["openid", "profile", "email"];

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct EverId;

#[async_trait]
impl Plugin for EverId {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.identity.ever-id"),
            "Ever ID",
            "Signs people in with their Ever ID.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn IdentityProvider>()
        .env(EnvVar::optional(ISSUER, "The https origin of Ever ID."))
        .env(EnvVar::optional(
            CLIENT_ID,
            "The client id of this server at Ever ID.",
        ))
        .env(
            EnvVar::optional(
                CLIENT_SECRET,
                "The client secret of this server at Ever ID.",
            )
            .secret(),
        )
        .capability(Capability::Http(vec![HostRule::InSetting(
            ISSUER.to_owned(),
        )]))
        .capability(Capability::Secrets(vec![CLIENT_SECRET.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn IdentityProvider>(|host| {
            let client = settings::client(host.env())?;
            Ok(Arc::new(EverIdProvider::new(host, client)))
        });
    }

    /// Set up when the issuer, the client id and the secret are all there.
    fn configured(&self, host: &HostHandle) -> Answer<()> {
        settings::client(host.env()).map(drop)
    }
}

/// The provider: the client of the issuer, and the host for the time and the calls.
struct EverIdProvider {
    host: HostHandle,
    client: Client,
}

impl EverIdProvider {
    const fn new(host: HostHandle, client: Client) -> Self {
        Self { host, client }
    }
}

fn description() -> ProviderDescription {
    ProviderDescription {
        id: ID.to_owned(),
        label: "Ever ID".to_owned(),
        scopes: SCOPES.map(str::to_owned).to_vec(),
        address_proof: AddressProof::Claim,
        opens_accounts: true,
        uses_proof_key: true,
        uses_nonce: true,
        has_registration: true,
    }
}

/// The person at Ever ID: the same one for the same issuer and `sub`, whatever their name and address.
fn profile(identity: Identity) -> Profile {
    let pair = serde_json::json!([identity.issuer, identity.subject()]);
    let digest = Sha256::digest(pair.to_string());
    let subject = hex(&digest);
    let email = identity.text("email").map(str::to_owned);
    let picture = identity
        .text("picture")
        .and_then(|picture| Url::parse(picture).ok());
    Profile {
        subject,
        email_proven: email.is_some() && identity.email_proven(),
        email,
        name: identity.name(),
        picture,
        tokens: identity.tokens,
    }
}

/// The bytes in lower-case hex.
fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    text
}

#[async_trait]
impl IdentityProvider for EverIdProvider {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<ProviderDescription> {
        Ok(description())
    }

    async fn start(&self, _: &Call, start: Start) -> Answer<Url> {
        let http = self.host.http()?;
        let scopes = description().scopes;
        let registration: &[(&str, &str)] = if start.registration {
            &[("prompt", "create")]
        } else {
            &[]
        };
        let now = self.host.now();
        self.client
            .start(http.as_ref(), now, &start, &scopes, registration)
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
