// SPDX-License-Identifier: Apache-2.0
//! Signing in with Facebook.
//!
//! Facebook is reached over plain OAuth 2.0 in version `v24.0`: the plugin asks for `email public_profile` and sends
//! the secret of the installation in the body of the exchange, without a proof key, as the old server did. Before it
//! reads who came back, it asks Facebook whether the token was given to this app and to which person (`debug_token`),
//! and the profile must be that person's. A person is known by the id of their profile. Facebook proves no address, so
//! it signs in only people who have an account already and opens none. It has no address that ends its session.

mod settings;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_core::env::EnvVar;
use ever_pinler_core::name::PluginId;
use ever_pinler_identity_provider_api::{
    AddressProof, IdentityProvider, Profile, ProviderDescription, ProviderTokens, Return,
    ReturnRefused, SignOut, Start, Token,
};
use ever_pinler_oidc::{OAuthClient, read_json};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::{HttpRequest, Outbound};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use serde::Deserialize;
use url::Url;

pub use settings::{AUTHORIZATION, CLIENT_ID, CLIENT_SECRET, TOKEN};

/// The id of the provider, in the address people come back to and beside every saved connection.
const ID: &str = "facebook";
/// What it asks the person to agree to.
const SCOPES: [&str; 2] = ["email", "public_profile"];
/// The hosts it calls: the one of the dialog and the one of the exchange and the documents.
const HOSTS: [&str; 2] = ["www.facebook.com", "graph.facebook.com"];
/// Whom a token was given to.
pub const DEBUG_TOKEN: &str = "https://graph.facebook.com/debug_token";
/// The profile of the person.
pub const ME: &str = "https://graph.facebook.com/me";
/// The fields of the profile it reads.
const FIELDS: &str = "id,name,email,picture";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Facebook;

#[async_trait]
impl Plugin for Facebook {
    fn manifest(&self) -> Manifest {
        let hosts = HOSTS.map(|host| HostRule::Named(host.to_owned()));
        Manifest::plugin(
            PluginId::from_static("ever.identity.facebook"),
            "Facebook",
            "Signs people in with their Facebook account.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn IdentityProvider>()
        .env(EnvVar::optional(
            CLIENT_ID,
            "The client id of this server at Facebook.",
        ))
        .env(
            EnvVar::optional(
                CLIENT_SECRET,
                "The client secret of this server at Facebook.",
            )
            .secret(),
        )
        .capability(Capability::Http(hosts.to_vec()))
        .capability(Capability::Secrets(vec![CLIENT_SECRET.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn IdentityProvider>(|host| {
            let client = settings::client(host.env())?;
            Ok(Arc::new(FacebookProvider { host, client }))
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

/// The provider: the client of Facebook, and the host for the time and the calls.
struct FacebookProvider {
    host: HostHandle,
    client: OAuthClient,
}

fn description() -> ProviderDescription {
    ProviderDescription {
        id: ID.to_owned(),
        label: "Facebook".to_owned(),
        scopes: SCOPES.map(str::to_owned).to_vec(),
        address_proof: AddressProof::Never,
        opens_accounts: false,
        uses_proof_key: false,
        uses_nonce: false,
        has_registration: false,
    }
}

/// What Facebook says of a token.
#[derive(Debug, Deserialize)]
struct Debugged {
    data: TokenData,
}

#[derive(Debug, Deserialize)]
struct TokenData {
    #[serde(default)]
    is_valid: bool,
    #[serde(default)]
    app_id: Option<String>,
    #[serde(default)]
    user_id: Option<String>,
}

/// The profile of a person at Facebook.
#[derive(Debug, Deserialize)]
struct Me {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    picture: Option<Picture>,
}

#[derive(Debug, Deserialize)]
struct Picture {
    data: PictureData,
}

#[derive(Debug, Deserialize)]
struct PictureData {
    #[serde(default)]
    url: Option<String>,
}

fn filled(text: Option<String>) -> Option<String> {
    text.filter(|text| !text.trim().is_empty())
}

impl FacebookProvider {
    /// The person the token was given to, when it was given to this app and is still valid.
    async fn holder(&self, http: &dyn Outbound, access: &Token) -> Answer<Option<String>> {
        let settings = self.client.settings();
        let app = format!("{}|{}", settings.client_id, settings.client_secret.reveal());
        let mut url = address(DEBUG_TOKEN)?;
        url.query_pairs_mut()
            .append_pair("input_token", access.reveal())
            .append_pair("access_token", &app);
        let request = HttpRequest::get(url).header("accept", "application/json");
        let debugged: Option<Debugged> = read_json(http, request).await?;
        let Some(Debugged { data }) = debugged else {
            return Ok(None);
        };
        let for_this_app = data.app_id.as_deref() == Some(settings.client_id.as_str());
        if !data.is_valid || !for_this_app {
            return Ok(None);
        }
        Ok(filled(data.user_id))
    }
}

/// The person, when the profile is the one the token was given to.
fn profile(me: Me, holder: &str, tokens: ProviderTokens) -> Option<Profile> {
    if me.id != holder {
        return None;
    }
    let picture = me.picture.and_then(|picture| picture.data.url);
    let picture = picture.and_then(|url| Url::parse(&url).ok());
    Some(Profile {
        subject: me.id,
        email: filled(me.email),
        email_proven: false,
        name: filled(me.name),
        picture,
        tokens,
    })
}

#[async_trait]
impl IdentityProvider for FacebookProvider {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<ProviderDescription> {
        Ok(description())
    }

    async fn start(&self, _: &Call, start: Start) -> Answer<Url> {
        Ok(self.client.start(&start, &description().scopes))
    }

    /// A token of another app, a profile of somebody else, or one that cannot be read brings nobody in.
    async fn finish(&self, _: &Call, back: Return) -> Answer<Result<Profile, ReturnRefused>> {
        let http = self.host.http()?;
        let http = http.as_ref();
        let exchanged = self.client.exchange(http, self.host.now(), &back).await?;
        let tokens = match exchanged {
            Ok(tokens) => tokens,
            Err(refused) => return Ok(Err(refused)),
        };
        let Some(holder) = self.holder(http, &tokens.access).await? else {
            return Ok(Err(ReturnRefused::UnableToGetUserInfo));
        };
        let mut url = address(ME)?;
        url.query_pairs_mut().append_pair("fields", FIELDS);
        let me: Option<Me> = self.client.read(http, url, &tokens.access).await?;
        let found = me.and_then(|me| profile(me, &holder, tokens));
        Ok(found.ok_or(ReturnRefused::UnableToGetUserInfo))
    }

    async fn sign_out(&self, _: &Call, _: SignOut) -> Answer<Option<Url>> {
        Ok(None)
    }
}
