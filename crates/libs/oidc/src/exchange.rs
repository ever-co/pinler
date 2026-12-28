// SPDX-License-Identifier: Apache-2.0
// The exchange started as `RelyingParty::exchange` and `with_userinfo` in `crates/auth/src/oidc.rs` of Ever Ops,
// Copyright 2026 Ever Co. LTD and contributors, Apache-2.0.
//! The exchange of the code at the token endpoint, and the profile endpoint for what the token lacks.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::contract::Answer;
use ever_pinler_identity_provider_api::{ProviderTokens, Return, Token};
use ever_pinler_plugin_api::outbound::{Bytes, HttpRequest, Method, Outbound};
use serde::Deserialize;
use serde_json::{Map, Value};
use time::{Duration, OffsetDateTime};
use url::form_urlencoded::{Serializer, byte_serialize};

use crate::discovery::{Metadata, options};
use crate::{ClientSettings, SecretIn, unavailable};

/// The claims the profile endpoint may add.
const PROFILE_CLAIMS: [&str; 6] = [
    "email",
    "email_verified",
    "name",
    "given_name",
    "family_name",
    "picture",
];

/// What the token endpoint handed out.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Granted {
    access_token: String,
    #[serde(default)]
    pub(crate) id_token: Option<String>,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    scope: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
}

impl Granted {
    /// The tokens, with the end of the access token counted from now.
    pub(crate) fn tokens(&self, now: OffsetDateTime) -> ProviderTokens {
        let lasts = self.expires_in.map(Duration::seconds);
        ProviderTokens {
            access: Token::new(self.access_token.clone()),
            refresh: self.refresh_token.clone().map(Token::new),
            identity: self.id_token.clone().map(Token::new),
            scope: self.scope.clone(),
            access_ends_at: lasts.map(|lasts| now + lasts),
            refresh_ends_at: None,
        }
    }
}

/// Exchanges the code with the proof key. The issuer refusing the code is the inner failure.
pub(crate) async fn code(
    http: &dyn Outbound,
    settings: &ClientSettings,
    metadata: &Metadata,
    back: &Return,
) -> Answer<Result<Granted, ()>> {
    let request = token_request(settings, metadata, back);
    let answer = http.send(request).await?;
    if answer.status >= 500 {
        return Err(unavailable(format!(
            "the token endpoint answered {}",
            answer.status
        )));
    }
    if !(200..300).contains(&answer.status) {
        return Ok(Err(()));
    }
    let granted = serde_json::from_slice(&answer.body.0);
    Ok(granted.map_err(|_| ()))
}

/// The form of the exchange, with the secret where the issuer wants it.
fn token_request(settings: &ClientSettings, metadata: &Metadata, back: &Return) -> HttpRequest {
    let mut form = Serializer::new(String::new());
    form.append_pair("grant_type", "authorization_code")
        .append_pair("code", back.code.reveal())
        .append_pair("redirect_uri", back.callback.as_str())
        .append_pair("code_verifier", back.proof_key.reveal());
    let mut request = HttpRequest::new(Method::Post, metadata.document.token_endpoint.clone())
        .header("accept", "application/json")
        .header("content-type", "application/x-www-form-urlencoded")
        .options(options());
    match settings.secret_in {
        SecretIn::Header => request = request.header("authorization", basic(settings)),
        SecretIn::Body => {
            form.append_pair("client_id", &settings.client_id)
                .append_pair("client_secret", settings.client_secret.reveal());
        }
    }
    request.body = Bytes(form.finish().into_bytes());
    request
}

/// `Basic` with the id and the secret, each written as in a form.
pub(crate) fn basic(settings: &ClientSettings) -> String {
    let id: String = byte_serialize(settings.client_id.as_bytes()).collect();
    let secret: String = byte_serialize(settings.client_secret.reveal().as_bytes()).collect();
    format!("Basic {}", STANDARD.encode(format!("{id}:{secret}")))
}

/// The claims of the token, completed from the profile endpoint when the address or its proof is missing. The profile
/// must be of the same subject.
pub(crate) async fn with_profile(
    http: &dyn Outbound,
    metadata: &Metadata,
    mut claims: Map<String, Value>,
    granted: &Granted,
) -> Answer<Result<Map<String, Value>, ()>> {
    let is_complete = claims.contains_key("email") && claims.contains_key("email_verified");
    let endpoint = metadata.document.userinfo_endpoint.clone();
    let (false, Some(endpoint)) = (is_complete, endpoint) else {
        return Ok(Ok(claims));
    };
    let bearer = format!("Bearer {}", granted.access_token);
    let request = HttpRequest::get(endpoint)
        .header("accept", "application/json")
        .header("authorization", bearer)
        .options(options());
    let answer = http.send(request).await?;
    if !(200..300).contains(&answer.status) {
        return Err(unavailable(format!(
            "the profile answered {}",
            answer.status
        )));
    }
    let profile: Map<String, Value> = serde_json::from_slice(&answer.body.0)
        .map_err(|_| unavailable("the profile is no document of an issuer"))?;
    if profile.get("sub") != claims.get("sub") {
        return Ok(Err(()));
    }
    for claim in PROFILE_CLAIMS {
        if let (false, Some(value)) = (claims.contains_key(claim), profile.get(claim)) {
            claims.insert(claim.to_owned(), value.clone());
        }
    }
    Ok(Ok(claims))
}
