// SPDX-License-Identifier: Apache-2.0
// This client started as `crates/auth/src/oidc.rs` and `crates/auth/src/issuers.rs` of Ever Ops, Copyright 2026 Ever
// Co. LTD and contributors, Apache-2.0.
//! The OpenID Connect client of the sign-in providers.
//!
//! One [`Client`] stands for this installation at one issuer. It reads the discovery document of the issuer at the first
//! use, again an hour later and again after a failure, so an issuer that is down when the server starts works as soon as
//! it is back. It writes the address a browser goes to, exchanges the code with its proof key, checks the signed token
//! (a key of the issuer signed it; issuer, audience, nonce and times hold), reads the profile where the token lacks the
//! address, and writes the address that ends a session at the issuer.
//!
//! [`OAuthClient`] does the plain OAuth 2.0 code flow for a provider that is no issuer: the address, the exchange of the
//! code with the secret in the body, and the documents the provider serves to the holder of the access token.
//!
//! It makes no call of its own: every call goes through the guarded client the plugin that uses it got from its host.
//! It keeps nothing of a person; the values that tie a return to its start come from `identity`.

mod claims;
mod discovery;
mod exchange;
mod keys;
mod oauth;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

use std::sync::{Arc, Mutex, PoisonError};

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::secret::Secret;
use ever_pinler_identity_provider_api::{ProviderTokens, Return, ReturnRefused, SignOut, Start};
use ever_pinler_plugin_api::outbound::Outbound;
use serde_json::{Map, Value};
use time::OffsetDateTime;
use url::Url;

use crate::discovery::Metadata;
pub use crate::oauth::{OAuthClient, OAuthSettings, installation, read_json};

/// How the secret of this installation goes to the token endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretIn {
    /// As `Authorization: Basic`, with the client id.
    Header,
    /// In the form, beside the client id.
    Body,
}

/// This installation at one issuer, as the settings name it.
#[derive(Debug, Clone)]
pub struct ClientSettings {
    /// The issuer, which its discovery document must name exactly.
    pub issuer: Url,
    /// The client id of this installation there.
    pub client_id: String,
    /// The client secret.
    pub client_secret: Secret,
    /// Where the secret goes.
    pub secret_in: SecretIn,
}

/// What the issuer said about the person who came back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// The issuer, as its token names it.
    pub issuer: String,
    /// The claims of the signed token, with those the profile endpoint added.
    pub claims: Map<String, Value>,
    /// What the issuer handed out.
    pub tokens: ProviderTokens,
}

impl Identity {
    /// The `sub` claim, which the checks of the token require.
    #[must_use]
    pub fn subject(&self) -> &str {
        self.text("sub").unwrap_or_default()
    }

    /// A claim that is text, without blanks around it, or nothing.
    #[must_use]
    pub fn text(&self, claim: &str) -> Option<&str> {
        let value = self.claims.get(claim)?.as_str()?.trim();
        (!value.is_empty()).then_some(value)
    }

    /// Whether the issuer says that the address was checked. Some issuers write it as text.
    #[must_use]
    pub fn email_proven(&self) -> bool {
        match self.claims.get("email_verified") {
            Some(Value::Bool(proven)) => *proven,
            Some(Value::String(proven)) => proven == "true",
            _ => false,
        }
    }

    /// The name, or the given and the family name together.
    #[must_use]
    pub fn name(&self) -> Option<String> {
        if let Some(name) = self.text("name") {
            return Some(name.to_owned());
        }
        let parts = [self.text("given_name"), self.text("family_name")];
        let both: Vec<&str> = parts.into_iter().flatten().collect();
        (!both.is_empty()).then(|| both.join(" "))
    }
}

/// The client of one issuer. It keeps what discovery said, and nothing else.
#[derive(Debug)]
pub struct Client {
    settings: ClientSettings,
    kept: Mutex<Option<Arc<Metadata>>>,
}

impl Client {
    /// A client that has read nothing yet.
    #[must_use]
    pub fn new(settings: ClientSettings) -> Self {
        Self {
            settings,
            kept: Mutex::default(),
        }
    }

    /// The settings it was made with.
    #[must_use]
    pub const fn settings(&self) -> &ClientSettings {
        &self.settings
    }

    /// The address at the issuer a browser goes to, with the members in the order the old server wrote them. `extra`
    /// comes last.
    ///
    /// # Errors
    ///
    /// When the discovery document cannot be read.
    pub async fn start(
        &self,
        http: &dyn Outbound,
        now: OffsetDateTime,
        start: &Start,
        scopes: &[String],
        extra: &[(&str, &str)],
    ) -> Answer<Url> {
        let metadata = self.metadata(http, now, false).await?;
        let mut address = metadata.document.authorization_endpoint.clone();
        let scope = scopes.join(" ");
        let mut members = address.query_pairs_mut();
        members
            .append_pair("response_type", "code")
            .append_pair("client_id", &self.settings.client_id)
            .append_pair("state", start.state.reveal())
            .append_pair("scope", &scope)
            .append_pair("redirect_uri", start.callback.as_str())
            .append_pair("nonce", start.nonce.reveal())
            .append_pair("code_challenge_method", "S256")
            .append_pair("code_challenge", &start.challenge);
        members.extend_pairs(extra);
        drop(members);
        Ok(address)
    }

    /// Exchanges the code, checks the signed token and completes it from the profile endpoint.
    ///
    /// # Errors
    ///
    /// When the issuer cannot be reached or answers with a failure of its own.
    pub async fn finish(
        &self,
        http: &dyn Outbound,
        now: OffsetDateTime,
        back: &Return,
    ) -> Answer<Result<Identity, ReturnRefused>> {
        let metadata = self.metadata(http, now, false).await?;
        if back
            .issuer
            .as_ref()
            .is_some_and(|issuer| !metadata.names(issuer))
        {
            return Ok(Err(ReturnRefused::IssuerMismatch));
        }
        let granted = exchange::code(http, &self.settings, &metadata, back).await?;
        let Ok(granted) = granted else {
            return Ok(Err(ReturnRefused::InvalidCode));
        };
        let Some(signed) = granted.id_token.clone() else {
            return Ok(Err(ReturnRefused::UnableToGetUserInfo));
        };
        let claims = self.verified(http, now, &metadata, &signed).await?;
        let checks = claims::Checks {
            issuer: &metadata.document.issuer,
            client_id: &self.settings.client_id,
            nonce: back.nonce.reveal(),
            now,
        };
        let Some(claims) = claims.filter(|claims| checks.hold(claims)) else {
            return Ok(Err(ReturnRefused::UnableToGetUserInfo));
        };
        let claims = exchange::with_profile(http, &metadata, claims, &granted).await?;
        let Ok(claims) = claims else {
            return Ok(Err(ReturnRefused::UnableToGetUserInfo));
        };
        Ok(Ok(Identity {
            issuer: metadata.document.issuer.clone(),
            claims,
            tokens: granted.tokens(now),
        }))
    }

    /// The address that ends the session at the issuer and sends the browser back, or none for an issuer without one.
    ///
    /// # Errors
    ///
    /// When the discovery document cannot be read.
    pub async fn sign_out(
        &self,
        http: &dyn Outbound,
        now: OffsetDateTime,
        sign_out: &SignOut,
    ) -> Answer<Option<Url>> {
        let metadata = self.metadata(http, now, false).await?;
        let Some(mut address) = metadata.document.end_session_endpoint.clone() else {
            return Ok(None);
        };
        let mut members = address.query_pairs_mut();
        if let Some(identity) = &sign_out.identity {
            members.append_pair("id_token_hint", identity.reveal());
        }
        members
            .append_pair("post_logout_redirect_uri", sign_out.return_to.as_str())
            .append_pair("client_id", &self.settings.client_id);
        drop(members);
        Ok(Some(address))
    }

    /// The claims of a token a key of the issuer signed. A key the issuer is not known to have makes its keys read
    /// again, at most once a minute.
    async fn verified(
        &self,
        http: &dyn Outbound,
        now: OffsetDateTime,
        metadata: &Metadata,
        signed: &str,
    ) -> Answer<Option<Map<String, Value>>> {
        match keys::verify(signed, &metadata.keys) {
            Err(keys::Unverified::UnknownKey) => {
                let again = self.metadata(http, now, true).await?;
                Ok(keys::verify(signed, &again.keys).ok())
            }
            other => Ok(other.ok()),
        }
    }

    /// What discovery said, read again when it is an hour old or when a token names a key it does not have.
    async fn metadata(
        &self,
        http: &dyn Outbound,
        now: OffsetDateTime,
        new_keys: bool,
    ) -> Answer<Arc<Metadata>> {
        let kept = self.kept().filter(|kept| kept.serves(now, new_keys));
        if let Some(kept) = kept {
            return Ok(kept);
        }
        let read = discovery::read(http, &self.settings.issuer, now, new_keys).await?;
        let read = Arc::new(read);
        *self.kept.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&read));
        Ok(read)
    }

    fn kept(&self) -> Option<Arc<Metadata>> {
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// The issuer cannot be reached or answers with something that is no answer of an issuer.
fn unavailable(log: impl Into<String>) -> CallError {
    CallError::retry("issuer_unavailable", log)
}

#[cfg(test)]
mod tests;
