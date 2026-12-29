// SPDX-License-Identifier: Apache-2.0
//! The session of a browser.

use ever_pinler_core::contract;
use ever_pinler_core::contract::Nothing;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};

use crate::people::PersonCard;

/// What is stored in place of the value a browser carries. Nobody gets back to the value from it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct SessionDigest(pub [u8; 32]);

impl std::fmt::Debug for SessionDigest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SessionDigest(..)")
    }
}

/// A session with its person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Session {
    /// Whose it is.
    pub person: PersonCard,
    /// When the person signed in. Some actions want a sign-in that is not old.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub started_at: OffsetDateTime,
    /// When it ends.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub ends_at: OffsetDateTime,
}

/// A key session somebody signed out of: a key that a browser held for some hours, sealed into its cookie. Nothing is
/// stored about one before that, so a copy of the cookie would open the workspace until its end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EndedKeySession {
    /// Which one it is, made of its cookie.
    pub digest: SessionDigest,
    /// When its cookie opens nothing by itself.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub ends_at: OffsetDateTime,
}

/// How long a sign-in counts as recent, for making and revoking keys and for changing the ways to sign in.
pub const FRESH_FOR: Duration = Duration::minutes(15);

impl Session {
    /// Whether it still holds. At the moment of its end it still does, as the old server read it.
    #[must_use]
    pub fn is_open(&self, now: OffsetDateTime) -> bool {
        now <= self.ends_at
    }

    /// Whether the person signed in less than [`FRESH_FOR`] ago.
    #[must_use]
    pub fn is_fresh(&self, now: OffsetDateTime) -> bool {
        now - self.started_at < FRESH_FOR
    }
}

contract! {
    /// Sessions, for whoever checks the credential of a request.
    pub trait Sessions = "identity.sessions" @ 1, Service {
        /// The session with this digest, or none after a sign-out. One that has ended may still be answered:
        /// [`Session::is_open`] decides.
        fn find(SessionDigest) -> Option<Session> as "find", resend Safe;
        /// Remembers a key session as ended, at least until the end of its cookie. Ending it twice changes nothing.
        fn end_key_session(EndedKeySession) -> Nothing as "end-key-session", resend Safe;
        /// Whether somebody signed out of the key session with this digest.
        fn key_session_has_ended(SessionDigest) -> bool as "key-session-has-ended", resend Safe;
    }
}
