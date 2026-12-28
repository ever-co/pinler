// SPDX-License-Identifier: Apache-2.0
//! A credential a request carries. It cannot be printed, logged or turned into JSON: only its kind shows.

use std::fmt;

use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, HeaderValue};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::secret::Secret;

/// The scheme of a key in `Authorization`. Its letters may be of any size, as before.
const KEY_SCHEME: &str = "Bearer";
/// The scheme of a session. It counts in this spelling only, as before.
const SESSION_SCHEME: &str = "PinlerSession";

/// What lets a caller in, before anything is looked up.
#[derive(Clone, PartialEq, Eq)]
pub enum Credential {
    /// An operator key, a key of the demo or an integration key: `Authorization: Bearer`, or the key session of a
    /// browser.
    Key(Secret),
    /// The session of an account or a visitor: `Authorization: PinlerSession`, or the session cookie of a browser.
    Session(Secret),
}

impl Credential {
    /// The credential of an `Authorization` header: one of the two schemes, one space and the value. Anything else holds
    /// none. The blanks after a header are no part of it.
    #[must_use]
    pub fn of_header(sent: &HeaderValue) -> Option<Self> {
        let text = sent.to_str().ok()?.trim_end_matches([' ', '\t']);
        let (scheme, value) = text.split_once(' ')?;
        if scheme == SESSION_SCHEME {
            return Some(Self::Session(Secret::new(value)));
        }
        let is_key = scheme.eq_ignore_ascii_case(KEY_SCHEME) && has_key_form(value);
        is_key.then(|| Self::Key(Secret::new(value)))
    }

    /// What kind it is, the only part that may be shown.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Key(_) => "key",
            Self::Session(_) => "session",
        }
    }

    /// The value itself. Call it where the value is compared or looked up, and nowhere earlier.
    #[must_use]
    pub fn reveal(&self) -> &str {
        match self {
            Self::Key(value) | Self::Session(value) => value.reveal(),
        }
    }
}

impl fmt::Debug for Credential {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Credential({})", self.kind())
    }
}

/// The `Authorization` header of a request, the first when there are several. An empty one counts as none where the caller
/// may be nobody, as the old free tools read it; everywhere else it is a wrong credential.
pub(crate) fn sent_by_header<'a>(
    headers: &'a HeaderMap,
    need: &CredentialNeed,
) -> Option<&'a HeaderValue> {
    let sent = headers.get(AUTHORIZATION)?;
    let is_blank = sent.as_bytes().trim_ascii().is_empty();
    let counts_as_none = is_blank && *need == CredentialNeed::Optional;
    (!counts_as_none).then_some(sent)
}

/// 32 to 512 printable characters without spaces: what a key of any kind looks like.
pub(crate) fn has_key_form(key: &str) -> bool {
    let fits = (32..=512).contains(&key.len());
    fits && key.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_header_holds_a_credential_in_its_one_form() {
        let value = "made-up-key-of-the-tests-00000000";
        let read = |text: String| {
            let header = HeaderValue::from_str(&text).expect("a header");
            let found = Credential::of_header(&header)?;
            Some((found.kind(), found.reveal().to_owned()))
        };
        let key = Some(("key", value.to_owned()));
        let session = Some(("session", value.to_owned()));
        assert_eq!(read(format!("Bearer {value}")), key);
        assert_eq!(read(format!("bEARER {value} ")), key);
        assert_eq!(read(format!("PinlerSession {value}")), session);
        for wrong in [
            String::new(),
            value.to_owned(),
            format!("Bearer  {value}"),
            format!("Bearer\t{value}"),
            format!("pinlersession {value}"),
            format!("Basic {value}"),
            "Bearer too-short".to_owned(),
            format!("Bearer {}", "a".repeat(513)),
        ] {
            assert_eq!(read(wrong.clone()), None, "{wrong}");
        }
    }

    #[test]
    fn printing_a_credential_shows_its_kind_only() {
        let key = Credential::Key(Secret::new("made-up-key-of-the-tests-00000000"));
        let session = Credential::Session(Secret::new("made-up-session-of-the-tests-000"));
        assert_eq!(format!("{key:?}"), "Credential(key)");
        assert_eq!(format!("{session:#?}"), "Credential(session)");
        assert_eq!(key.reveal(), "made-up-key-of-the-tests-00000000");
    }
}
