// SPDX-License-Identifier: Apache-2.0
// The checks started as `check_claims` in `crates/auth/src/oidc.rs` of Ever Ops, Copyright 2026 Ever Co. LTD and
// contributors, Apache-2.0.
//! The checks of a signed token after its signature: who wrote it, for whom, for which start, and when.

use serde_json::{Map, Value};
use time::OffsetDateTime;

/// How far the clocks of the issuer and of this server may be apart.
const TOLERANCE_SECONDS: i64 = 30;
/// The longest subject.
const LONGEST_SUBJECT: usize = 255;

/// What a token must say.
#[derive(Debug)]
pub(crate) struct Checks<'a> {
    /// The issuer, exactly as discovery names it.
    pub(crate) issuer: &'a str,
    /// This installation, which must be the audience and, where the token names one, the party it went to.
    pub(crate) client_id: &'a str,
    /// The nonce of the start.
    pub(crate) nonce: &'a str,
    pub(crate) now: OffsetDateTime,
}

impl Checks<'_> {
    /// Whether every check holds.
    pub(crate) fn hold(&self, claims: &Map<String, Value>) -> bool {
        self.is_issuer(claims)
            && self.is_for_us(claims)
            && self.is_in_time(claims)
            && self.is_our_start(claims)
            && has_subject(claims)
    }

    fn is_issuer(&self, claims: &Map<String, Value>) -> bool {
        text(claims, "iss") == Some(self.issuer)
    }

    fn is_for_us(&self, claims: &Map<String, Value>) -> bool {
        let is_audience = match claims.get("aud") {
            Some(Value::String(audience)) => audience == self.client_id,
            Some(Value::Array(audiences)) => audiences
                .iter()
                .any(|one| one.as_str() == Some(self.client_id)),
            _ => false,
        };
        let party = claims.get("azp");
        let is_party = party.is_none_or(|party| party.as_str() == Some(self.client_id));
        is_audience && is_party
    }

    fn is_in_time(&self, claims: &Map<String, Value>) -> bool {
        let now = self.now.unix_timestamp();
        let ends = claims.get("exp").and_then(Value::as_i64);
        let issued = claims.get("iat").and_then(Value::as_i64);
        let is_open = ends.is_some_and(|ends| now < ends + TOLERANCE_SECONDS);
        let is_past = issued.is_some_and(|issued| issued <= now + TOLERANCE_SECONDS);
        is_open && is_past
    }

    fn is_our_start(&self, claims: &Map<String, Value>) -> bool {
        let nonce = text(claims, "nonce").unwrap_or_default();
        same(nonce.as_bytes(), self.nonce.as_bytes())
    }
}

fn has_subject(claims: &Map<String, Value>) -> bool {
    let subject = text(claims, "sub").unwrap_or_default();
    !subject.is_empty() && subject.len() <= LONGEST_SUBJECT
}

fn text<'a>(claims: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    claims.get(name)?.as_str()
}

/// Compares in the same time whatever the first difference is.
fn same(left: &[u8], right: &[u8]) -> bool {
    let differences = left
        .iter()
        .zip(right)
        .fold(0_u8, |found, (one, other)| found | (one ^ other));
    left.len() == right.len() && differences == 0
}
