// SPDX-License-Identifier: Apache-2.0
//! `workspaces` in memory.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{KeyId, PersonId, WorkspaceId};
use ever_pinler_core::principal::{Role, Workspace, WorkspaceKind};
use ever_pinler_identity_api::{MAX_IDS, People, PersonCard};
use time::OffsetDateTime;

use crate::{
    IntegrationKey, IntegrationKeys, KeyDigest, Member, Membership, Memberships, OwnerName,
    PersonWorkspace,
};

/// The services of `workspaces` without a database. A copy shares the same members and keys.
#[derive(Clone)]
pub struct FakeWorkspaces {
    people: Arc<dyn People>,
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Default)]
struct State {
    joined: Vec<Joined>,
    keys: BTreeMap<KeyDigest, IntegrationKey>,
}

/// One person who joined one workspace.
#[derive(Debug, Clone)]
struct Joined {
    person: PersonId,
    workspace: Workspace,
    role: Role,
    at: OffsetDateTime,
}

impl FakeWorkspaces {
    /// Nobody has joined anything yet. `people` says who somebody is and what belongs to them.
    #[must_use]
    pub fn new(people: Arc<dyn People>) -> Self {
        Self {
            people,
            state: Arc::default(),
        }
    }

    /// Lets a person join a workspace, or changes their role in it.
    pub fn add_member(
        &self,
        person: PersonId,
        workspace: &Workspace,
        role: Role,
        at: OffsetDateTime,
    ) {
        self.remove_member(Membership {
            person,
            workspace: workspace.id,
        });
        self.state().joined.push(Joined {
            person,
            workspace: workspace.clone(),
            role,
            at,
        });
    }

    /// Takes a person out of a workspace.
    pub fn remove_member(&self, membership: Membership) {
        let is_other = |one: &Joined| one.membership() != membership;
        self.state().joined.retain(is_other);
    }

    /// Adds a key, or changes the one with this digest.
    pub fn add_key(&self, digest: KeyDigest, key: IntegrationKey) {
        self.state().keys.insert(digest, key);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Who joined what, the oldest first.
    fn joined(&self, is_meant: impl Fn(&Joined) -> bool) -> Vec<Joined> {
        let mut joined = self.state().joined.clone();
        joined.retain(is_meant);
        joined.sort_by_key(|one| (one.at, one.workspace.name.clone(), one.person));
        joined
    }

    /// The people with these ids, however many they are.
    async fn cards(&self, call: &Call, ids: &[PersonId]) -> Answer<BTreeMap<PersonId, PersonCard>> {
        let mut cards = BTreeMap::new();
        for part in ids.chunks(MAX_IDS) {
            let found = self.people.find(call, part.to_vec()).await?;
            cards.extend(found.into_iter().map(|card| (card.id, card)));
        }
        Ok(cards)
    }

    /// The names of the owners of those workspaces that came with a person.
    async fn owner_names(
        &self,
        call: &Call,
        workspaces: &[Workspace],
    ) -> Answer<BTreeMap<WorkspaceId, OwnerName>> {
        let personal = workspaces.iter().filter(|one| came_with_a_person(one));
        let personal: Vec<WorkspaceId> = personal.map(|one| one.id).collect();
        let mut names = BTreeMap::new();
        for part in personal.chunks(MAX_IDS) {
            for owner in self.people.owners_of(call, part.to_vec()).await? {
                let PersonCard { name, email, .. } = owner.person;
                names.insert(owner.workspace, OwnerName { name, email });
            }
        }
        Ok(names)
    }
}

impl Joined {
    const fn membership(&self) -> Membership {
        Membership {
            person: self.person,
            workspace: self.workspace.id,
        }
    }
}

const fn came_with_a_person(workspace: &Workspace) -> bool {
    matches!(
        workspace.kind,
        WorkspaceKind::Personal | WorkspaceKind::Visitor
    )
}

impl std::fmt::Debug for FakeWorkspaces {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let state = self.state();
        let (members, keys) = (state.joined.len(), state.keys.len());
        write!(formatter, "FakeWorkspaces({members} members, {keys} keys)")
    }
}

#[async_trait]
impl Memberships for FakeWorkspaces {
    async fn role(&self, call: &Call, asked: Membership) -> Answer<Option<Role>> {
        let found = self.joined(|one| one.membership() == asked);
        let Some(role) = found.first().map(|one| one.role) else {
            return Ok(None);
        };
        let cards = self.cards(call, &[asked.person]).await?;
        let card = cards.get(&asked.person);
        let own = card.is_some_and(|card| card.own_workspace.id == asked.workspace);
        Ok((!own).then_some(role))
    }

    async fn workspaces_of(&self, call: &Call, person: PersonId) -> Answer<Vec<PersonWorkspace>> {
        let mut cards = self.cards(call, &[person]).await?;
        let Some(card) = cards.remove(&person) else {
            return Ok(Vec::new());
        };
        let own = card.own_workspace;
        let joined = self.joined(|one| one.person == person && one.workspace.id != own.id);
        let mut roles = vec![(own, Role::Owner)];
        roles.extend(joined.into_iter().map(|one| (one.workspace, one.role)));
        let workspaces: Vec<Workspace> = roles.iter().map(|(one, _)| one.clone()).collect();
        let mut owners = self.owner_names(call, &workspaces).await?;
        let listed = roles.into_iter().map(|(workspace, role)| PersonWorkspace {
            owner: owners.remove(&workspace.id),
            workspace,
            role,
        });
        Ok(listed.collect())
    }

    async fn people_of(&self, call: &Call, workspace: WorkspaceId) -> Answer<Vec<Member>> {
        let owners = self.people.owners_of(call, vec![workspace]).await?;
        let mut people: Vec<Member> = owners
            .into_iter()
            .map(|owner| member(owner.person, Role::Owner, None))
            .collect();
        let own = |person| people.iter().any(|owner| owner.person == person);
        let joined = self.joined(|one| one.workspace.id == workspace && !own(one.person));
        let ids: Vec<PersonId> = joined.iter().map(|one| one.person).collect();
        let mut cards = self.cards(call, &ids).await?;
        people.extend(joined.into_iter().filter_map(|one| {
            let card = cards.remove(&one.person)?;
            Some(member(card, one.role, Some(one.at)))
        }));
        Ok(people)
    }
}

fn member(card: PersonCard, role: Role, joined_at: Option<OffsetDateTime>) -> Member {
    Member {
        person: card.id,
        name: card.name,
        email: card.email,
        role,
        joined_at,
        removable: joined_at.is_some(),
    }
}

#[async_trait]
impl IntegrationKeys for FakeWorkspaces {
    async fn find(&self, _: &Call, digest: KeyDigest) -> Answer<Option<IntegrationKey>> {
        Ok(self.state().keys.get(&digest).copied())
    }

    async fn approves_for(&self, call: &Call, id: KeyId) -> Answer<Option<PersonId>> {
        let workspace = call.scope()?.workspace();
        let state = self.state();
        let asked = |key: &&IntegrationKey| key.id == id && key.workspace == workspace;
        let key = state.keys.values().find(asked);
        let key = key.filter(|key| key.revoked_at.is_none());
        Ok(key.and_then(|key| key.may_approve))
    }
}
