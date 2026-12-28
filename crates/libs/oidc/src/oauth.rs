// SPDX-License-Identifier: Apache-2.0
//! The plain OAuth 2.0 code flow, for a provider that is no OpenID Connect issuer: the address a browser goes to, the
//! exchange of the code, and the documents the provider serves to the holder of the access token. No signed token is
//! checked here: who came back is what the provider's own documents say.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_core::secret::Secret;
use ever_pinler_identity_provider_api::{ProviderTokens, Return, ReturnRefused, Start, Token};
use ever_pinler_plugin_api::outbound::{Bytes, HttpRequest, Method, Outbound};
use serde::de::DeserializeOwned;
use time::OffsetDateTime;
use url::Url;
use url::form_urlencoded::Serializer;

use crate::discovery::options;
use crate::exchange::Granted;
use crate::unavailable;

/// This installation at one provider, as the settings and the provider's own documentation name it.
#[derive(Debug, Clone)]
pub struct OAuthSettings {
    /// Where a browser signs in.
    pub authorization: Url,
    /// Where the code is exchanged.
    pub token: Url,
    /// The client id of this installation there.
    pub client_id: String,
    /// The client secret, which goes in the body of the exchange.
    pub client_secret: Secret,
    /// Whether the start carries the challenge of a proof key (S256), and the exchange the key.
    pub uses_proof_key: bool,
}

/// The client of one provider. It keeps nothing between calls.
#[derive(Debug, Clone)]
pub struct OAuthClient {
    settings: OAuthSettings,
}

impl OAuthClient {
    /// A client with these settings.
    #[must_use]
    pub const fn new(settings: OAuthSettings) -> Self {
        Self { settings }
    }

    /// The settings it was made with.
    #[must_use]
    pub const fn settings(&self) -> &OAuthSettings {
        &self.settings
    }

    /// The address at the provider a browser goes to, with the members in the order the old server wrote them.
    #[must_use]
    pub fn start(&self, start: &Start, scopes: &[String]) -> Url {
        let mut address = self.settings.authorization.clone();
        let scope = scopes.join(" ");
        let mut members = address.query_pairs_mut();
        members
            .append_pair("response_type", "code")
            .append_pair("client_id", &self.settings.client_id)
            .append_pair("state", start.state.reveal())
            .append_pair("scope", &scope)
            .append_pair("redirect_uri", start.callback.as_str());
        if self.settings.uses_proof_key {
            members
                .append_pair("code_challenge_method", "S256")
                .append_pair("code_challenge", &start.challenge);
        }
        drop(members);
        address
    }

    /// Exchanges the code. A provider that does not take it is the inner failure, also one that answers 200 with an
    /// error and no token.
    ///
    /// # Errors
    ///
    /// When the provider cannot be reached or fails on its side.
    pub async fn exchange(
        &self,
        http: &dyn Outbound,
        now: OffsetDateTime,
        back: &Return,
    ) -> Answer<Result<ProviderTokens, ReturnRefused>> {
        let request = self.token_request(back);
        let answer = http.send(request).await?;
        if answer.status >= 500 {
            return Err(unavailable(format!(
                "the token endpoint answered {}",
                answer.status
            )));
        }
        if !(200..300).contains(&answer.status) {
            return Ok(Err(ReturnRefused::InvalidCode));
        }
        let granted: Result<Granted, _> = serde_json::from_slice(&answer.body.0);
        let Ok(granted) = granted else {
            return Ok(Err(ReturnRefused::InvalidCode));
        };
        Ok(Ok(granted.tokens(now)))
    }

    /// The form of the exchange, with the secret in the body.
    fn token_request(&self, back: &Return) -> HttpRequest {
        let settings = &self.settings;
        let mut form = Serializer::new(String::new());
        form.append_pair("grant_type", "authorization_code")
            .append_pair("code", back.code.reveal())
            .append_pair("redirect_uri", back.callback.as_str());
        if settings.uses_proof_key {
            form.append_pair("code_verifier", back.proof_key.reveal());
        }
        form.append_pair("client_id", &settings.client_id)
            .append_pair("client_secret", settings.client_secret.reveal());
        let mut request = HttpRequest::new(Method::Post, settings.token.clone())
            .header("accept", "application/json")
            .header("content-type", "application/x-www-form-urlencoded");
        request.body = Bytes(form.finish().into_bytes());
        request.options(options())
    }

    /// A document the provider serves to the holder of the access token. None: the provider refused the token, or
    /// answered with no such document.
    ///
    /// # Errors
    ///
    /// When the provider cannot be reached or fails on its side.
    pub async fn read<T: DeserializeOwned>(
        &self,
        http: &dyn Outbound,
        address: Url,
        access: &Token,
    ) -> Answer<Option<T>> {
        let bearer = format!("Bearer {}", access.reveal());
        let request = HttpRequest::get(address)
            .header("accept", "application/json")
            .header("authorization", bearer);
        read_json(http, request).await
    }
}

/// The client id and the client secret of this installation at a provider, from the two settings `names` gives in this
/// order. A half that is missing or blank leaves the provider out.
///
/// # Errors
///
/// `not_set_up`, naming the setting that is missing, and never its value.
pub fn installation(
    env: &DeclaredEnv,
    names: [&str; 2],
    provider: &str,
) -> Answer<(String, Secret)> {
    let [id_name, secret_name] = names;
    let not_set = |name: &str| {
        CallError::halt(
            "not_set_up",
            format!("{name} is not set, so nobody signs in with {provider}"),
        )
    };
    let id = env.get(id_name).map(str::trim);
    let id = id.filter(|id| !id.is_empty());
    let id = id.ok_or_else(|| not_set(id_name))?;
    let secret = env.secret(secret_name);
    let secret = secret.filter(|secret| !secret.reveal().trim().is_empty());
    let secret = secret.ok_or_else(|| not_set(secret_name))?;
    Ok((id.to_owned(), secret.clone()))
}

/// The JSON document a request is answered with, read within the limits of a sign-in. None: the provider refused, or
/// answered with no such document.
///
/// # Errors
///
/// When the provider cannot be reached or fails on its side.
pub async fn read_json<T: DeserializeOwned>(
    http: &dyn Outbound,
    request: HttpRequest,
) -> Answer<Option<T>> {
    let answer = http.send(request.options(options())).await?;
    if answer.status >= 500 {
        return Err(unavailable(format!(
            "the provider answered {}",
            answer.status
        )));
    }
    if !(200..300).contains(&answer.status) {
        return Ok(None);
    }
    Ok(serde_json::from_slice(&answer.body.0).ok())
}

#[cfg(test)]
mod tests;
