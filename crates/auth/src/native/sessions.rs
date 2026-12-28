// SPDX-License-Identifier: Apache-2.0
//! Sessions: looked up in the module `identity` on every request, never kept, never made longer.

use std::fmt;
use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::secret::Secret;
use ever_pinler_identity_api::{
    EndedKeySession, PersonCard, PersonKind, Session, SessionDigest, Sessions,
};
use time::OffsetDateTime;

use crate::derive::DerivedKeys;
use crate::settings::AuthSettings;

/// The lengths of a session value the old server looked up.
const SHORTEST_SESSION: usize = 32;
const LONGEST_SESSION: usize = 512;

/// Checks the session a request carries.
#[derive(Clone)]
pub struct SessionCheck {
    /// Absent when nobody can sign in: then every session is refused without a read.
    digests: Option<DerivedKeys>,
    sessions: Arc<dyn Sessions>,
}

impl fmt::Debug for SessionCheck {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let signs_in = self.digests.is_some();
        write!(formatter, "SessionCheck(signs in: {signs_in})")
    }
}

impl SessionCheck {
    /// Sessions of the sign-in the settings set up. Where no sign-in method counts, no session does either.
    #[must_use]
    pub fn new(settings: &AuthSettings, sessions: Arc<dyn Sessions>) -> Self {
        let secret = settings.secret.as_ref().filter(|_| settings.methods.any());
        Self {
            digests: secret.and_then(DerivedKeys::new),
            sessions,
        }
    }

    /// The open session of this value, with its person, or none. A session at or past its end, an unknown one, and
    /// one whose person has no proven address and is no visitor count as none. A store that does not answer is an
    /// error, never none.
    pub async fn check(
        &self,
        call: &Call,
        value: &Secret,
        now: OffsetDateTime,
    ) -> Answer<Option<Session>> {
        let Some(digests) = &self.digests else {
            return Ok(None);
        };
        let value = value.reveal();
        if !has_session_form(value) {
            return Ok(None);
        }
        let Some(digest) = digests.session_digest(value) else {
            return Ok(None);
        };
        let found = self.sessions.find(call, digest).await?;
        let holds = |session: &Session| session.is_open(now) && may_sign_in(&session.person);
        Ok(found.filter(holds))
    }

    /// Whether somebody signed out of this key session.
    pub(super) async fn key_session_has_ended(
        &self,
        call: &Call,
        digest: SessionDigest,
    ) -> Answer<bool> {
        self.sessions.key_session_has_ended(call, digest).await
    }

    /// Ends this key session for every copy of its cookie.
    pub(super) async fn end_key_session(&self, call: &Call, ended: EndedKeySession) -> Answer<()> {
        self.sessions.end_key_session(call, ended).await?;
        Ok(())
    }
}

/// 32 to 512 of the signs a session cookie carried, as the old server checked before a read.
fn has_session_form(value: &str) -> bool {
    let fits = (SHORTEST_SESSION..=LONGEST_SESSION).contains(&value.len());
    let signs = value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"%+/_=.~-".contains(&byte));
    fits && signs
}

/// A person with a proven address, or a visitor.
fn may_sign_in(person: &PersonCard) -> bool {
    let is_visitor = matches!(person.kind, PersonKind::Visitor { .. });
    person.is_proven() || is_visitor
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_value_has_the_form_the_old_server_looked_up() {
        assert!(has_session_form(&"a".repeat(32)));
        assert!(has_session_form(&"Az09%+/_=.~-".repeat(4)));
        assert!(has_session_form(&"a".repeat(512)));
        for wrong in [
            "a".repeat(31),
            "a".repeat(513),
            format!("{} b", "a".repeat(32)),
            format!("{}:", "a".repeat(32)),
        ] {
            assert!(!has_session_form(&wrong), "{wrong}");
        }
    }
}
