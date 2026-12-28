// SPDX-License-Identifier: Apache-2.0
// The reading of discovery started as `RelyingParty::meta` in `crates/auth/src/oidc.rs` of Ever Ops, Copyright 2026 Ever
// Co. LTD and contributors, Apache-2.0.
//! What the issuer says about itself: its addresses and its keys.

use ever_pinler_core::contract::Answer;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpRequest, Outbound};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use time::{Duration, OffsetDateTime};
use url::Url;

use crate::keys::Jwks;
use crate::unavailable;

/// What discovery said is read again after this long.
const READ_AGAIN_AFTER: Duration = Duration::HOUR;
/// A token with a key nobody knows makes the keys read again, at most this often.
const KEYS_AT_MOST_EVERY: Duration = Duration::MINUTE;
/// The longest wait for one document.
const WAIT_MS: u64 = 10_000;
/// The longest document.
const MOST_BYTES: u64 = 1024 * 1024;

/// The discovery document, the members this client uses.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct Document {
    pub(crate) issuer: String,
    pub(crate) authorization_endpoint: Url,
    pub(crate) token_endpoint: Url,
    pub(crate) jwks_uri: Url,
    #[serde(default)]
    pub(crate) userinfo_endpoint: Option<Url>,
    #[serde(default)]
    pub(crate) end_session_endpoint: Option<Url>,
}

impl Document {
    fn endpoints(&self) -> impl Iterator<Item = &Url> {
        let named = [
            &self.authorization_endpoint,
            &self.token_endpoint,
            &self.jwks_uri,
        ];
        let optional = [&self.userinfo_endpoint, &self.end_session_endpoint];
        named.into_iter().chain(optional.into_iter().flatten())
    }
}

/// The document with the keys, and when they were read.
#[derive(Debug)]
pub(crate) struct Metadata {
    pub(crate) document: Document,
    pub(crate) keys: Jwks,
    read_at: OffsetDateTime,
    /// Read because a token named a key nobody knew.
    for_keys: bool,
}

impl Metadata {
    /// Whether it still serves: younger than an hour, and for new keys only when it was itself read for them less than a
    /// minute ago, so made-up key ids cost the issuer one reading a minute.
    pub(crate) fn serves(&self, now: OffsetDateTime, new_keys: bool) -> bool {
        let age = now - self.read_at;
        if age >= READ_AGAIN_AFTER {
            return false;
        }
        !new_keys || (self.for_keys && age < KEYS_AT_MOST_EVERY)
    }

    /// Whether an issuer named in a return is this one.
    pub(crate) fn names(&self, issuer: &str) -> bool {
        trimmed(issuer) == trimmed(&self.document.issuer)
    }
}

/// Reads the document and the keys of an issuer.
pub(crate) async fn read(
    http: &dyn Outbound,
    issuer: &Url,
    now: OffsetDateTime,
    for_keys: bool,
) -> Answer<Metadata> {
    let address = discovery_address(issuer)?;
    let document: Document = json(http, address, "discovery").await?;
    if trimmed(&document.issuer) != trimmed(issuer.as_str()) {
        let log = format!(
            "discovery names the issuer {}, the settings {issuer}",
            document.issuer
        );
        return Err(unavailable(log));
    }
    let is_secure = issuer.scheme() == "https";
    if is_secure
        && document
            .endpoints()
            .any(|endpoint| endpoint.scheme() != "https")
    {
        return Err(unavailable("discovery names an address without https"));
    }
    let keys: Jwks = json(http, document.jwks_uri.clone(), "the keys").await?;
    Ok(Metadata {
        document,
        keys,
        read_at: now,
        for_keys,
    })
}

fn discovery_address(issuer: &Url) -> Answer<Url> {
    let address = format!(
        "{}/.well-known/openid-configuration",
        trimmed(issuer.as_str())
    );
    Url::parse(&address).map_err(|_| unavailable("the issuer is no address"))
}

fn trimmed(issuer: &str) -> &str {
    issuer.trim_end_matches('/')
}

/// The limits of a call to the issuer. Its host is the operator's, so it may stand in a private network.
pub(crate) fn options() -> CallOptions {
    CallOptions {
        timeout_ms: WAIT_MS,
        max_bytes: MOST_BYTES,
        private_network: true,
        ..CallOptions::default()
    }
}

/// A JSON document the issuer serves.
pub(crate) async fn json<T: DeserializeOwned>(
    http: &dyn Outbound,
    address: Url,
    what: &str,
) -> Answer<T> {
    let request = HttpRequest::get(address)
        .header("accept", "application/json")
        .options(options());
    let answer = http.send(request).await?;
    if !(200..300).contains(&answer.status) {
        return Err(unavailable(format!("{what} answered {}", answer.status)));
    }
    let read = serde_json::from_slice(&answer.body.0);
    read.map_err(|_| unavailable(format!("{what} is no document of an issuer")))
}
