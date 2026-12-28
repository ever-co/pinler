// SPDX-License-Identifier: Apache-2.0
//! Keys a person made for another program.

use std::collections::BTreeSet;

use ever_pinler_core::access::{APPROVE, ScopeDecl};
use ever_pinler_core::contract;
use ever_pinler_core::id::{KeyId, PersonId, WorkspaceId};
use ever_pinler_core::name::ScopeName;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// What is stored in place of a key: its SHA-256. Nobody gets back to the key from it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct KeyDigest(pub [u8; 32]);

impl std::fmt::Debug for KeyDigest {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("KeyDigest(..)")
    }
}

/// What a key may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum KeyScope {
    /// Reads.
    Read,
    /// Reads, and starts research.
    Research,
}

impl KeyScope {
    /// Every scope, as the host learns them: a key that may start research also reads, as the old guard let it. The last
    /// one is no choice for a new key: an owner gives it to a key later, see [`IntegrationKey::may_approve`].
    #[must_use]
    pub fn declared() -> Vec<ScopeDecl> {
        let read = Self::Read.name();
        let research = ScopeDecl {
            name: Self::Research.name(),
            title: "Research".to_owned(),
            includes: vec![read.clone()],
        };
        let read = ScopeDecl {
            name: read,
            title: "Read only".to_owned(),
            includes: Vec::new(),
        };
        let approve = ScopeDecl {
            name: APPROVE,
            title: "Approve".to_owned(),
            includes: Vec::new(),
        };
        vec![read, research, approve]
    }

    /// The name routes and tools ask for.
    #[must_use]
    pub const fn name(self) -> ScopeName {
        match self {
            Self::Read => ScopeName::from_static("read"),
            Self::Research => ScopeName::from_static("research"),
        }
    }
}

/// A key as it is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IntegrationKey {
    /// The key, for records.
    pub id: KeyId,
    /// Who made it.
    pub person: PersonId,
    /// The workspace that belonged to this person when they made it. The key works there, and only as long as the
    /// workspace is still theirs.
    pub workspace: WorkspaceId,
    /// What it may do.
    pub scope: KeyScope,
    /// When it ends.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub ends_at: OffsetDateTime,
    /// When it was revoked.
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub revoked_at: Option<OffsetDateTime>,
    /// The owner who let it approve. Nobody: it prepares, and a person says yes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub may_approve: Option<PersonId>,
}

impl IntegrationKey {
    /// Whether the key itself still works. At its end it does not. Whoever checks a credential also asks whether the
    /// address of its person is proven and whether [`Self::workspace`] is still theirs.
    #[must_use]
    pub fn is_open(&self, now: OffsetDateTime) -> bool {
        self.revoked_at.is_none() && now < self.ends_at
    }

    /// The scopes a request with this key holds.
    #[must_use]
    pub fn scopes(&self) -> BTreeSet<ScopeName> {
        let approve = self.may_approve.map(|_| APPROVE);
        let scopes = [Some(self.scope.name()), approve];
        scopes.into_iter().flatten().collect()
    }
}

contract! {
    /// Integration keys, for whoever checks the credential of a request.
    pub trait IntegrationKeys = "workspaces.integration-keys" @ 1, Service {
        /// The key with this digest, also when it has ended or was revoked: [`IntegrationKey::is_open`] decides.
        fn find(KeyDigest) -> Option<IntegrationKey> as "find", resend Safe;
        /// The owner who let this key of the workspace of the call approve. Nobody: it may not, or not any more, or the key
        /// was revoked. A module asks it in the request that says yes, because the approval names the owner beside the key.
        fn approves_for(KeyId) -> Option<PersonId> as "approves-for", resend Safe;
    }
}
