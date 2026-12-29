// SPDX-License-Identifier: Apache-2.0
//! Public social activity through a workspace's Treg connection.

mod decode;
mod request;
#[cfg(test)]
mod tests;

use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, Verified};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use ever_pinler_social_source_api::{ReadAsk, Reading, SocialSource};
use std::sync::Arc;

/// The plugin identifier in a workspace's connected accounts.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.social.treg");
const TOKEN: &str = "teamToken";
const HOST: &str = "treg.to";
const REJECTED: &str = "Check your Treg team token and its permissions.";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct Treg;

#[async_trait]
impl Plugin for Treg {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PLUGIN_ID,
            "Treg",
            "Read public profiles and posts on X, Instagram, TikTok, YouTube, Facebook and LinkedIn. Each page can use paid credits.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn SocialSource>()
        .credentials(CredentialsSchema::new(vec![CredentialField::secret(
            TOKEN,
            "Team token",
        )]))
        .capability(Capability::Http(vec![HostRule::Named(HOST.to_owned())]))
        .capability(Capability::Secrets(vec![TOKEN.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn SocialSource>(|host| Ok(Arc::new(Source(host))));
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        request::token(host).map(drop)
    }

    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        let request = request::account(&host)?;
        let result = host.http()?.send(request).await?;
        match result.status {
            200 => Ok(Verified::Works { note: None }),
            401 | 403 => Ok(Verified::Refused {
                sentence: REJECTED.to_owned(),
            }),
            _ => Err(request::failure(&result)),
        }
    }
}

struct Source(HostHandle);

#[async_trait]
impl SocialSource for Source {
    async fn read(&self, _: &Call, ask: ReadAsk) -> Answer<Reading> {
        let request = request::page(&self.0, &ask)?;
        let answer = self.0.http()?.send(request).await?;
        if !answer.is_success() {
            if answer.status == 404 && answer.header("x-treg-error").is_none() {
                return decode::missing(&ask);
            }
            return Err(request::failure(&answer));
        }
        let body = serde_json::from_slice(&answer.body.0).map_err(|_| invalid_response())?;
        decode::reading(&ask, &body)
    }
}

fn invalid_response() -> CallError {
    CallError::permanent("social_data_invalid", "unexpected social data")
        .person("The service returned incomplete data. Check the account before refreshing.")
}
