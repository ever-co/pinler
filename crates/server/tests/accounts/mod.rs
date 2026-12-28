// SPDX-License-Identifier: Apache-2.0
//! Two modules that stand in for the ones that know people, their sessions and their keys: one session and one
//! integration key that work, and a key whose lookup fails.

use std::sync::Arc;

use ever_pinler_auth::derive::DerivedKeys;
use ever_pinler_core::access::ScopeDecl;
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::{Clock as _, SystemClock};
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::id::{KeyId, PersonId};
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Role;
use ever_pinler_core::secret::Secret;
use ever_pinler_identity_api::testing::{FakeIdentity, person};
use ever_pinler_identity_api::{People, PersonCard, Sessions};
use ever_pinler_module_api::{Module, ServiceRegistrar};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_workspaces_api::testing::FakeWorkspaces;
use ever_pinler_workspaces_api::{
    IntegrationKey, IntegrationKeys, KeyDigest, KeyScope, Memberships,
};
use sha2::{Digest as _, Sha256};
use time::Duration;
use uuid::Uuid;

/// What the two modules know.
#[derive(Clone)]
pub struct Accounts {
    identity: FakeIdentity,
    workspaces: FakeWorkspaces,
    broken: KeyDigest,
}

/// The values the server is to know, all of them made up.
pub struct Known<'a> {
    /// The secret of the settings, which the digest of a session is made with.
    pub auth_secret: &'a str,
    /// A session that is open.
    pub session: &'a str,
    /// An integration key that works.
    pub key: &'a str,
    /// An integration key whose lookup fails.
    pub broken_key: &'a str,
}

fn digest_of(key: &str) -> KeyDigest {
    KeyDigest(Sha256::digest(key).into())
}

/// A key of the workspace of this person.
fn key_of(somebody: &PersonCard) -> IntegrationKey {
    IntegrationKey {
        id: KeyId(Uuid::from_u128(9)),
        person: somebody.id,
        workspace: somebody.own_workspace.id,
        scope: KeyScope::Research,
        ends_at: SystemClock.now() + Duration::DAY,
        revoked_at: None,
        may_approve: None,
    }
}

impl Accounts {
    /// A person who signed in, with a key of their own workspace.
    pub fn new(known: &Known<'_>) -> Self {
        let identity = FakeIdentity::new();
        let somebody = person(1);
        identity.add_person(somebody.clone());
        let now = SystemClock.now();
        let keys = DerivedKeys::new(&Secret::new(known.auth_secret)).expect("keys");
        let digest = keys.session_digest(known.session).expect("a digest");
        identity.add_session(
            digest,
            somebody.id,
            now - Duration::HOUR,
            now + Duration::DAY,
        );
        let people: Arc<dyn People> = Arc::new(identity.clone());
        let workspaces = FakeWorkspaces::new(people);
        let own = &somebody.own_workspace;
        workspaces.add_member(somebody.id, own, Role::Owner, now - Duration::DAY);
        workspaces.add_key(digest_of(known.key), key_of(&somebody));
        Self {
            identity,
            workspaces,
            broken: digest_of(known.broken_key),
        }
    }

    /// Takes the key back, as its person does.
    pub fn revoke(&self, key: &str) {
        let revoked = IntegrationKey {
            revoked_at: Some(SystemClock.now()),
            ..key_of(&person(1))
        };
        self.workspaces.add_key(digest_of(key), revoked);
    }

    /// The module that knows people and their sessions.
    pub fn identity(&self) -> Knows {
        Knows {
            id: ModuleId::from_static("identity"),
            accounts: self.clone(),
        }
    }

    /// The module that knows who joined which workspace, and the keys.
    pub fn workspaces(&self) -> Knows {
        Knows {
            id: ModuleId::from_static("workspaces"),
            accounts: self.clone(),
        }
    }
}

#[async_trait]
impl IntegrationKeys for Accounts {
    async fn find(&self, call: &Call, digest: KeyDigest) -> Answer<Option<IntegrationKey>> {
        if digest == self.broken {
            return Err(CallError::retry(
                "unavailable",
                "the store of keys does not answer",
            ));
        }
        IntegrationKeys::find(&self.workspaces, call, digest).await
    }

    async fn approves_for(&self, call: &Call, id: KeyId) -> Answer<Option<PersonId>> {
        self.workspaces.approves_for(call, id).await
    }
}

/// One of the two modules.
pub struct Knows {
    id: ModuleId,
    accounts: Accounts,
}

impl Module for Knows {
    fn id(&self) -> ModuleId {
        self.id.clone()
    }

    fn manifest(&self) -> Manifest {
        let manifest = Manifest::module(self.id(), "Accounts", "Knows.", Version::new(0, 1, 0));
        if self.id.as_str() == "identity" {
            manifest.provides::<dyn Sessions>().provides::<dyn People>()
        } else {
            manifest
                .provides::<dyn Memberships>()
                .provides::<dyn IntegrationKeys>()
        }
    }

    fn scopes(&self) -> Vec<ScopeDecl> {
        if self.id.as_str() == "workspaces" {
            KeyScope::declared()
        } else {
            Vec::new()
        }
    }

    fn services(&self, registrar: &mut ServiceRegistrar) {
        let accounts = self.accounts.clone();
        if self.id.as_str() == "identity" {
            let identity = accounts.identity.clone();
            registrar.provide::<dyn Sessions>(move |_| Arc::new(identity.clone()));
            let identity = accounts.identity;
            registrar.provide::<dyn People>(move |_| Arc::new(identity.clone()));
        } else {
            let members = accounts.workspaces.clone();
            registrar.provide::<dyn Memberships>(move |_| Arc::new(members.clone()));
            registrar.provide::<dyn IntegrationKeys>(move |_| Arc::new(accounts.clone()));
        }
    }
}
