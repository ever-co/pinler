// SPDX-License-Identifier: Apache-2.0
//! The account of a browser, for the operations below `/api/auth/` that other modules answer. Those check it themselves, in
//! the order of that surface, so the host reads no credential for them.

use ever_pinler_core::contract;
use ever_pinler_core::problem::Problem;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::sessions::Session;

/// The name of the session cookie. Over an encrypted connection it carries [`SECURE_PREFIX`] in front.
pub const SESSION_COOKIE: &str = "pinler-id.session_token";

/// What a browser only sends back over an encrypted connection, so a site without encryption cannot set it.
pub const SECURE_PREFIX: &str = "__Secure-";

/// The `Cookie` header of a request, as the browser sent it. It carries the session, so it is never shown.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct BrowserCookies(pub String);

impl std::fmt::Debug for BrowserCookies {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("BrowserCookies(..)")
    }
}

impl BrowserCookies {
    /// The value of the session cookie. Over an encrypted connection only the name with [`SECURE_PREFIX`] counts. A
    /// value that is not 32 to 512 characters of those a session cookie is made of counts as none.
    #[must_use]
    pub fn session(&self, encrypted: bool) -> Option<&str> {
        let prefix = if encrypted { SECURE_PREFIX } else { "" };
        let is_session = |name: &str| name.strip_prefix(prefix) == Some(SESSION_COOKIE);
        let mut pairs = self
            .0
            .split(';')
            .filter_map(|pair| pair.trim().split_once('='));
        let (_, value) = pairs.find(|(name, _)| is_session(name))?;
        let fits = |one: u8| one.is_ascii_alphanumeric() || b"%+/_=.~-".contains(&one);
        let is_value = (32..=512).contains(&value.len()) && value.bytes().all(fits);
        is_value.then_some(value)
    }
}

contract! {
    /// The account behind the cookies of a browser.
    pub trait Accounts = "identity.accounts" @ 1, Service {
        /// The session of an account with a proven address. Refused with [`sign_in_is_off`] when no way to sign in is
        /// switched on, and with [`no_verified_account`] for no session, the session of a visitor, or an address that
        /// is not proven. One that has ended may still be answered: [`Session::is_open`] decides, and
        /// [`Session::is_fresh`] for what wants a recent sign-in.
        fn verified(BrowserCookies) -> Result<Session, Problem> as "verified", resend Safe;
    }
}

/// No way to sign in is switched on.
#[must_use]
pub fn sign_in_is_off() -> Problem {
    Problem::not_found("Account sign-in is unavailable.")
}

/// A change that a page of another site asked for.
#[must_use]
pub fn foreign_origin() -> Problem {
    Problem::forbidden("foreign_origin", "Invalid sign-in origin.")
}

/// A body that is no JSON object, has a member nobody knows, or is over [`MOST_BODY_BYTES`].
#[must_use]
pub fn unreadable_body() -> Problem {
    Problem::bad_request("Invalid sign-in request.")
}

/// A body over [`MOST_BODY_BYTES`] that a page of the app sent. A program hears [`unreadable_body`].
#[must_use]
pub fn body_too_long() -> Problem {
    Problem::new(413, "request_too_large", "Sign-in request too large.")
}

/// The longest body of a request to the sign-in addresses.
pub const MOST_BODY_BYTES: usize = 16_384;

/// Nobody, a visitor, or a person who has not proven their address.
#[must_use]
pub fn no_verified_account() -> Problem {
    Problem::unauthorized("Sign in with your verified account.")
}

/// A sign-in that is not recent, for what wants one.
#[must_use]
pub fn session_is_old() -> Problem {
    let message = "Sign in again to change your account settings.";
    Problem::forbidden("SESSION_NOT_FRESH", message)
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALUE: &str = "made-up.value_of+a/session~cookie%3D=";

    fn cookies(text: &str) -> BrowserCookies {
        BrowserCookies(text.to_owned())
    }

    #[test]
    fn the_session_cookie_is_found_among_the_others() {
        let header = format!("theme=dark; {SESSION_COOKIE}={VALUE};other=1");
        assert_eq!(cookies(&header).session(false), Some(VALUE));
        let secure = format!("theme=dark;{SECURE_PREFIX}{SESSION_COOKIE}={VALUE}");
        assert_eq!(cookies(&secure).session(true), Some(VALUE));
        let longest = format!("{SESSION_COOKIE}={}", "a".repeat(512));
        assert!(cookies(&longest).session(false).is_some());
    }

    #[test]
    fn a_cookie_by_another_name_or_out_of_shape_is_no_session() {
        let plain = format!("{SESSION_COOKIE}={VALUE}");
        assert_eq!(
            cookies(&plain).session(true),
            None,
            "set without encryption"
        );
        let secure = format!("{SECURE_PREFIX}{SESSION_COOKIE}={VALUE}");
        assert_eq!(cookies(&secure).session(false), None);
        let others = [
            format!("pinler-id.state={VALUE}"),
            format!("x{SESSION_COOKIE}={VALUE}"),
            format!("{SESSION_COOKIE}={}", &VALUE[..31]),
            format!("{SESSION_COOKIE}={}", "a".repeat(513)),
            format!("{SESSION_COOKIE}=\"{VALUE}\""),
            String::new(),
        ];
        for header in others {
            assert_eq!(cookies(&header).session(false), None, "{header}");
        }
    }

    #[test]
    fn cookies_are_not_written_into_a_log() {
        let header = cookies(&format!("{SESSION_COOKIE}={VALUE}"));
        assert_eq!(format!("{header:?}"), "BrowserCookies(..)");
    }
}
