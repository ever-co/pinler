// SPDX-License-Identifier: Apache-2.0
//! Who may do what in a workspace, for the operations of this module and for other modules.

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::id::{KeyId, PersonId, WorkspaceId};
use ever_pinler_core::principal::{Role, Workspace, WorkspaceKind};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, unanswered, workspaces};
use ever_pinler_identity_api::{MAX_IDS, People, PersonCard};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_workspaces_api::{
    IntegrationKey, IntegrationKeys, KeyDigest, Member, Membership, Memberships, OwnerName,
    PersonWorkspace,
};
use time::OffsetDateTime;

use crate::store;
use crate::tables::{key, member};

#[derive(Clone)]
pub(crate) struct WorkspacesService(pub(crate) ModuleContext);

impl WorkspacesService {
    /// Who is who. Asked of `identity`, whose tables nobody else reads.
    pub(crate) async fn people(&self) -> Answer<Arc<dyn People>> {
        let people = self.0.provider::<dyn People>().await;
        people.map_err(|why| CallError::retry("people", why.to_string()))
    }

    /// Whether the workspace is the person's own. A row of the time they had joined it stays when the operator gives it
    /// to them, and gives no role there.
    async fn is_own(&self, call: &Call, asked: Membership) -> Answer<bool> {
        let cards = self.cards(call, &[asked.person]).await?;
        let card = cards.get(&asked.person);
        Ok(card.is_some_and(|card| card.own_workspace.id == asked.workspace))
    }

    /// The people with these ids, however many they are.
    pub(crate) async fn cards(
        &self,
        call: &Call,
        ids: &[PersonId],
    ) -> Answer<BTreeMap<PersonId, PersonCard>> {
        let people = self.people().await?;
        let mut cards = BTreeMap::new();
        for part in ids.chunks(MAX_IDS) {
            let found = people.find(call, part.to_vec()).await?;
            cards.extend(found.into_iter().map(|card| (card.id, card)));
        }
        Ok(cards)
    }

    /// The names of the owners of those workspaces that came with a person.
    pub(crate) async fn owner_names(
        &self,
        call: &Call,
        workspaces: &[Workspace],
    ) -> Answer<BTreeMap<WorkspaceId, OwnerName>> {
        let personal = workspaces.iter().filter(|one| came_with_a_person(one));
        let personal: Vec<WorkspaceId> = personal.map(|one| one.id).collect();
        let people = self.people().await?;
        let mut names = BTreeMap::new();
        for part in personal.chunks(MAX_IDS) {
            for owner in people.owners_of(call, part.to_vec()).await? {
                let PersonCard { name, email, .. } = owner.person;
                names.insert(owner.workspace, OwnerName { name, email });
            }
        }
        Ok(names)
    }

    /// What a person joined, the oldest first, without a workspace that is gone.
    async fn joined_by(&self, person: PersonId) -> Result<Vec<(Workspace, Role)>, DbErr> {
        let txn = self.0.db().plain_txn().await?;
        let rows = store::members::joined_by(&txn, person).await?;
        let ids = rows.iter().map(|row| WorkspaceId(row.workspace_id));
        let found = workspaces::by_ids(&txn, ids).await?;
        txn.commit().await?;
        let by_id = found.into_iter().map(|one| (one.id.uuid(), one));
        let mut by_id: BTreeMap<_, _> = by_id.collect();
        let joined = rows.into_iter().filter_map(|row| {
            let workspace = by_id.remove(&row.workspace_id)?;
            Some((workspace, row.role.into()))
        });
        Ok(joined.collect())
    }

    /// The role of the row of a person in a workspace. The transaction ends before anybody else is asked, since the other
    /// modules take their connections from the same pool.
    async fn role_row(&self, asked: Membership) -> Result<Option<Role>, DbErr> {
        let txn = self.0.db().plain_txn().await?;
        let role = store::members::role(&txn, asked).await?;
        txn.commit().await?;
        Ok(role)
    }

    async fn who_joined(&self, workspace: WorkspaceId) -> Result<Vec<member::Model>, DbErr> {
        let txn = self.0.db().plain_txn().await?;
        store::members::who_joined(&txn, workspace).await
    }

    async fn key_behind(&self, digest: KeyDigest) -> Result<Option<IntegrationKey>, DbErr> {
        let txn = self.0.db().plain_txn().await?;
        let found = store::keys::behind(&txn, digest).await?;
        txn.commit().await?;
        let Some((workspace, id)) = found else {
            return Ok(None);
        };
        let scope = TenantScope::for_workspace(workspace);
        let key = store::keys::find(&self.0.txn(&scope).await?, id).await?;
        Ok(key.map(IntegrationKey::from))
    }
}

const fn came_with_a_person(workspace: &Workspace) -> bool {
    matches!(
        workspace.kind,
        WorkspaceKind::Personal | WorkspaceKind::Visitor
    )
}

pub(crate) fn member_of(card: PersonCard, role: Role, joined_at: Option<OffsetDateTime>) -> Member {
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
impl Memberships for WorkspacesService {
    async fn role(&self, call: &Call, asked: Membership) -> Answer<Option<Role>> {
        let role = self.role_row(asked).await.map_err(unanswered)?;
        let Some(role) = role else {
            return Ok(None);
        };
        if self.is_own(call, asked).await? {
            return Ok(None);
        }
        Ok(Some(role))
    }

    async fn workspaces_of(&self, call: &Call, person: PersonId) -> Answer<Vec<PersonWorkspace>> {
        let mut cards = self.cards(call, &[person]).await?;
        let Some(card) = cards.remove(&person) else {
            return Ok(Vec::new());
        };
        let own = card.own_workspace;
        let mut joined = self.joined_by(person).await.map_err(unanswered)?;
        joined.retain(|(workspace, _)| workspace.id != own.id);
        joined.insert(0, (own, Role::Owner));
        let workspaces: Vec<Workspace> = joined.iter().map(|(one, _)| one.clone()).collect();
        let mut owners = self.owner_names(call, &workspaces).await?;
        let listed = joined.into_iter().map(|(workspace, role)| PersonWorkspace {
            owner: owners.remove(&workspace.id),
            workspace,
            role,
        });
        Ok(listed.collect())
    }

    async fn people_of(&self, call: &Call, workspace: WorkspaceId) -> Answer<Vec<Member>> {
        let owners = self
            .people()
            .await?
            .owners_of(call, vec![workspace])
            .await?;
        let owners = owners.into_iter().map(|owner| owner.person);
        let owners = owners.map(|card| member_of(card, Role::Owner, None));
        let mut people: Vec<Member> = owners.collect();
        let mut joined = self.who_joined(workspace).await.map_err(unanswered)?;
        let is_owner = |id| people.iter().any(|one| one.person.uuid() == id);
        joined.retain(|row| !is_owner(row.person_id));
        let ids: Vec<PersonId> = joined.iter().map(|row| PersonId(row.person_id)).collect();
        let mut cards = self.cards(call, &ids).await?;
        people.extend(joined.into_iter().filter_map(|row| {
            let card = cards.remove(&PersonId(row.person_id))?;
            Some(member_of(card, row.role.into(), Some(row.created_at)))
        }));
        Ok(people)
    }
}

#[async_trait]
impl IntegrationKeys for WorkspacesService {
    async fn find(&self, _: &Call, digest: KeyDigest) -> Answer<Option<IntegrationKey>> {
        self.key_behind(digest).await.map_err(unanswered)
    }

    async fn approves_for(&self, call: &Call, id: KeyId) -> Answer<Option<PersonId>> {
        let txn = self.0.txn(&call.scope()?).await.map_err(unanswered)?;
        let key = store::keys::find(&txn, id).await.map_err(unanswered)?;
        let key = key.filter(|key| key.revoked_at.is_none());
        Ok(key.and_then(|key| key.approval_by).map(PersonId))
    }
}

impl From<key::Model> for IntegrationKey {
    fn from(row: key::Model) -> Self {
        Self {
            id: KeyId(row.id),
            person: PersonId(row.person_id),
            workspace: WorkspaceId(row.workspace_id),
            scope: row.scope.into(),
            ends_at: row.ends_at,
            revoked_at: row.revoked_at,
            may_approve: row.approval_by.map(PersonId),
        }
    }
}

#[cfg(test)]
mod tests;
