// SPDX-License-Identifier: Apache-2.0
// The check of a signature started as `verify_jws` in `crates/auth/src/oidc.rs` of Ever Ops, Copyright 2026 Ever Co. LTD
// and contributors, Apache-2.0.
//! The keys of an issuer, and the check that one of them signed a token.
//!
//! Three ways of signing count: RS256, ES256 on P-256 and EdDSA on Ed25519. A token without a signature, or with a
//! shared secret for one, never does.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::signature::{
    ECDSA_P256_SHA256_FIXED, ED25519, RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents,
    UnparsedPublicKey,
};
use serde::Deserialize;
use serde_json::{Map, Value};

/// The keys of an issuer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub(crate) struct Jwks {
    #[serde(default)]
    keys: Vec<Jwk>,
}

/// One key, the members this client reads.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct Jwk {
    kty: String,
    #[serde(default)]
    kid: Option<String>,
    #[serde(default, rename = "use")]
    usage: Option<String>,
    #[serde(default)]
    alg: Option<String>,
    #[serde(default)]
    crv: Option<String>,
    #[serde(default)]
    n: Option<String>,
    #[serde(default)]
    e: Option<String>,
    #[serde(default)]
    x: Option<String>,
    #[serde(default)]
    y: Option<String>,
}

/// The header of a signed token.
#[derive(Debug, Deserialize)]
struct Header {
    alg: String,
    #[serde(default)]
    kid: Option<String>,
    #[serde(default)]
    crit: Option<Value>,
}

/// Why a token does not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unverified {
    /// No key of the issuer fits its header, so the keys may have changed.
    UnknownKey,
    /// Its form, its way of signing or its signature.
    Refused,
}

/// A way of signing that counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Signing {
    Rsa,
    P256,
    Ed25519,
}

impl Signing {
    fn of(alg: &str) -> Option<Self> {
        match alg {
            "RS256" => Some(Self::Rsa),
            "ES256" => Some(Self::P256),
            "EdDSA" => Some(Self::Ed25519),
            _ => None,
        }
    }

    const fn key_type(self) -> &'static str {
        match self {
            Self::Rsa => "RSA",
            Self::P256 => "EC",
            Self::Ed25519 => "OKP",
        }
    }

    const fn curve(self) -> Option<&'static str> {
        match self {
            Self::Rsa => None,
            Self::P256 => Some("P-256"),
            Self::Ed25519 => Some("Ed25519"),
        }
    }
}

/// The claims of a compact token one of these keys signed.
pub(crate) fn verify(token: &str, keys: &Jwks) -> Result<Map<String, Value>, Unverified> {
    let parts: Vec<&str> = token.split('.').collect();
    let [head, body, signature] = parts.as_slice() else {
        return Err(Unverified::Refused);
    };
    let header: Header = decoded_json(head)?;
    let Some(signing) = Signing::of(&header.alg) else {
        return Err(Unverified::Refused);
    };
    if header.crit.is_some() {
        return Err(Unverified::Refused);
    }
    let fitting: Vec<&Jwk> = keys
        .keys
        .iter()
        .filter(|key| key.fits(signing, &header))
        .collect();
    if fitting.is_empty() {
        return Err(Unverified::UnknownKey);
    }
    let signature = decoded(signature)?;
    let message = format!("{head}.{body}");
    let signed = |key: &&Jwk| key.signed(signing, message.as_bytes(), &signature);
    if !fitting.iter().any(signed) {
        return Err(Unverified::Refused);
    }
    decoded_json(body)
}

impl Jwk {
    fn fits(&self, signing: Signing, header: &Header) -> bool {
        let is_type = self.kty == signing.key_type();
        let is_for_signing = self.usage.as_deref().is_none_or(|usage| usage == "sig");
        let is_way = self.alg.as_deref().is_none_or(|alg| alg == header.alg);
        let is_curve = signing
            .curve()
            .is_none_or(|curve| self.crv.as_deref() == Some(curve));
        let is_named = header.kid.is_none() || self.kid == header.kid;
        is_type && is_for_signing && is_way && is_curve && is_named
    }

    fn signed(&self, signing: Signing, message: &[u8], signature: &[u8]) -> bool {
        let checked = match signing {
            Signing::Rsa => self.rsa(message, signature),
            Signing::P256 => self.p256(message, signature),
            Signing::Ed25519 => self.ed25519(message, signature),
        };
        checked.is_some()
    }

    fn rsa(&self, message: &[u8], signature: &[u8]) -> Option<()> {
        let n = member(self.n.as_deref())?;
        let e = member(self.e.as_deref())?;
        let key = RsaPublicKeyComponents { n: &n, e: &e };
        key.verify(&RSA_PKCS1_2048_8192_SHA256, message, signature)
            .ok()
    }

    /// The point of the key is `04 || x || y`; the signature is `r || s`.
    fn p256(&self, message: &[u8], signature: &[u8]) -> Option<()> {
        let x = member(self.x.as_deref())?;
        let y = member(self.y.as_deref())?;
        if x.len() != 32 || y.len() != 32 {
            return None;
        }
        let point = [&[4_u8][..], &x, &y].concat();
        let key = UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, point);
        key.verify(message, signature).ok()
    }

    fn ed25519(&self, message: &[u8], signature: &[u8]) -> Option<()> {
        let x = member(self.x.as_deref())?;
        let key = UnparsedPublicKey::new(&ED25519, x);
        key.verify(message, signature).ok()
    }
}

fn member(value: Option<&str>) -> Option<Vec<u8>> {
    decoded(value?).ok()
}

fn decoded(part: &str) -> Result<Vec<u8>, Unverified> {
    let part = part.trim_end_matches('=');
    URL_SAFE_NO_PAD
        .decode(part)
        .map_err(|_| Unverified::Refused)
}

fn decoded_json<T: serde::de::DeserializeOwned>(part: &str) -> Result<T, Unverified> {
    let bytes = decoded(part)?;
    serde_json::from_slice(&bytes).map_err(|_| Unverified::Refused)
}
