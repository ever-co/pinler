// SPDX-License-Identifier: Apache-2.0
//! Keys: those of the operator and of the demo in memory, integration keys in the module that stores them.

use std::fmt;
use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Caller, Principal, Workspace};
use ever_pinler_core::secret::Secret;
use ever_pinler_identity_api::People;
use ever_pinler_workspaces_api::{IntegrationKey, IntegrationKeys, KeyDigest};
use sha2::{Digest as _, Sha256};
use time::OffsetDateTime;

use crate::settings::{AuthSettings, DemoSettings};

/// How an integration key starts. The rest is base64url of 32 random bytes.
const INTEGRATION_KEY_START: &str = "pnl_";
const INTEGRATION_KEY_BODY: usize = 43;

/// Whether a value has the form of an integration key. Only such a value is looked up in the store, so a wrong
/// operator key costs no read.
#[must_use]
pub fn is_integration_key(value: &str) -> bool {
    let Some(body) = value.strip_prefix(INTEGRATION_KEY_START) else {
        return false;
    };
    let is_base64url = body
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
    body.len() == INTEGRATION_KEY_BODY && is_base64url
}

/// A workspace the settings name that the server did not make sure of at start.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the workspace {0} of a key was not made at start")]
pub struct MissingWorkspace(
    /// The name in the settings.
    pub WorkspaceName,
);

/// The keys that live in memory: the operator's and those of the demo roles, each with the caller it lets in. Only
/// their digests are kept.
#[derive(Clone, Default)]
pub struct KeyBook {
    entries: Vec<([u8; 32], Principal)>,
}

impl fmt::Debug for KeyBook {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "KeyBook({} keys)", self.entries.len())
    }
}

impl KeyBook {
    /// The keys of the settings, each in its workspace. `workspaces` are those the server made sure of at start for
    /// [`AuthSettings::named_workspaces`].
    pub fn of(settings: &AuthSettings, workspaces: &[Workspace]) -> Result<Self, MissingWorkspace> {
        let find = |name: &WorkspaceName| {
            let found = workspaces.iter().find(|one| &one.name == name).cloned();
            found.ok_or_else(|| MissingWorkspace(name.clone()))
        };
        let mut entries = Vec::new();
        for key in &settings.operator_keys {
            let principal = Principal {
                workspace: find(&key.workspace)?,
                caller: Caller::OperatorKey,
            };
            entries.push((digest(key.key.reveal()), principal));
        }
        for (role, key) in settings.demo.iter().flat_map(DemoSettings::role_keys) {
            let principal = Principal {
                workspace: find(&role.workspace)?,
                caller: Caller::DemoRole {
                    id: role.id.to_owned(),
                },
            };
            entries.push((digest(key.reveal()), principal));
        }
        Ok(Self { entries })
    }

    /// The caller a key in memory lets in. Every entry is compared, so the time taken says nothing about which one
    /// matched.
    fn find(&self, value: &str) -> Option<&Principal> {
        let sent = digest(value);
        let mut found = None;
        for (kept, principal) in &self.entries {
            let matches = same(kept, &sent);
            if matches && found.is_none() {
                found = Some(principal);
            }
        }
        found
    }
}

/// Checks a key: in the store first when it has the form of an integration key, then in memory.
#[derive(Clone)]
pub struct Keys {
    book: KeyBook,
    stored: Arc<dyn IntegrationKeys>,
    people: Arc<dyn People>,
}

impl fmt::Debug for Keys {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Keys")
            .field("book", &self.book)
            .finish_non_exhaustive()
    }
}

impl Keys {
    /// Keys from memory, the store of integration keys, and the people who made them.
    #[must_use]
    pub fn new(book: KeyBook, stored: Arc<dyn IntegrationKeys>, people: Arc<dyn People>) -> Self {
        Self {
            book,
            stored,
            people,
        }
    }

    /// Whether a value is a key: one in memory, or one with the form of an integration key. Nothing is read.
    #[must_use]
    pub fn knows(&self, value: &str) -> bool {
        is_integration_key(value) || self.book.find(value).is_some()
    }

    /// The caller a key lets in, or nobody. A stored key decides alone: one that ended, was revoked, whose person has
    /// no proven address or whose workspace is no longer theirs lets nobody in, also when the operator set the same
    /// value. A store that does not answer is an error, never nobody.
    pub async fn check(
        &self,
        call: &Call,
        key: &Secret,
        now: OffsetDateTime,
    ) -> Answer<Option<Principal>> {
        let value = key.reveal();
        if is_integration_key(value) {
            let found = self.stored.find(call, KeyDigest(digest(value))).await?;
            if let Some(stored) = found {
                return self.stored_caller(call, &stored, now).await;
            }
        }
        Ok(self.book.find(value).cloned())
    }

    async fn stored_caller(
        &self,
        call: &Call,
        key: &IntegrationKey,
        now: OffsetDateTime,
    ) -> Answer<Option<Principal>> {
        if !key.is_open(now) {
            return Ok(None);
        }
        let cards = self.people.find(call, vec![key.person]).await?;
        let card = cards.into_iter().find(|card| card.id == key.person);
        let works = card.filter(|card| card.is_proven() && card.own_workspace.id == key.workspace);
        let principal = works.map(|card| Principal {
            workspace: card.own_workspace,
            caller: Caller::IntegrationKey {
                id: key.id,
                scopes: key.scopes(),
            },
        });
        Ok(principal)
    }
}

fn digest(value: &str) -> [u8; 32] {
    Sha256::digest(value).into()
}

/// Whether two digests are equal, looking at every byte.
fn same(kept: &[u8; 32], sent: &[u8; 32]) -> bool {
    let differences = kept
        .iter()
        .zip(sent)
        .fold(0_u8, |seen, (one, other)| seen | (one ^ other));
    differences == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pnl_and_43_base64url_signs_have_the_form_of_an_integration_key() {
        let body = "a".repeat(43);
        assert!(is_integration_key(&format!("pnl_{body}")));
        assert!(is_integration_key(&format!(
            "pnl_{}",
            "-_09AZaz".repeat(5) + "abc"
        )));
        for wrong in [
            format!("pnl_{}", "a".repeat(42)),
            format!("pnl_{}", "a".repeat(44)),
            format!("PNL_{body}"),
            format!("pnl_{}=", "a".repeat(42)),
            format!("pnl_{}+", "a".repeat(42)),
            "acme-operator-key-made-up-for-tests-000".to_owned(),
        ] {
            assert!(!is_integration_key(&wrong), "{wrong}");
        }
    }

    #[test]
    fn digests_are_the_same_only_when_every_byte_is() {
        let one = digest("made-up-key-of-the-tests-00000000");
        let mut other = one;
        assert!(same(&one, &other));
        other[31] ^= 1;
        assert!(!same(&one, &other));
    }
}
