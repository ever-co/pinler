// SPDX-License-Identifier: Apache-2.0
//! How somebody is let into a workspace: an owner makes a link, and one person uses it once.

use std::collections::BTreeSet;

use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::principal::{Person, Principal, Role, Workspace};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::{DbErr, Txn, workspaces};
use ever_pinler_events::{AuditEntry, Door};
use ever_pinler_http::{ApiError, ApiResult};
use ever_pinler_identity_api::PersonCard;
use ever_pinler_vault::{fingerprint, new_token};
use ever_pinler_workspaces_api::{Membership, OwnerName};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::people::{about, owner, owns, word};
use crate::refusals::{
    NO_PERSON, link_is_spent, member_already, no_invitation, not_an_owner, own_workspace,
    too_many_invitations,
};
use crate::service::WorkspacesService;
use crate::store;
use crate::tables::{invitation, member};

/// How long a link works.
const WORKS_FOR: Duration = Duration::days(7);
/// How many invitations of one workspace can be open at the same time.
const MOST_OPEN: u64 = 50;
/// For the log: the workspace of the caller left the list of workspaces between the guard and here, so nothing holds
/// the count of its open links.
const GONE: &str =
    "the workspace of the caller is not in the list of workspaces any more; no link was made";

/// An invitation with the names of who made it and who used it, as far as these people are still there.
pub(crate) struct Sent {
    pub(crate) row: invitation::Model,
    pub(crate) maker: Option<OwnerName>,
    pub(crate) user: Option<OwnerName>,
}

/// What a link offers.
pub(crate) struct Offer {
    pub(crate) workspace: Workspace,
    pub(crate) role: Role,
    pub(crate) ends_at: OffsetDateTime,
    pub(crate) sent_by: OwnerName,
    /// Whose personal workspace it is.
    pub(crate) owner: Option<OwnerName>,
    /// The person who asks, and who would join.
    pub(crate) guest: Option<OwnerName>,
}

impl WorkspacesService {
    /// The invitation and the token of its link, which nobody can read again.
    pub(crate) async fn invite(&self, caller: &Principal, role: Role) -> ApiResult<(Sent, Secret)> {
        let inviter = owner(caller)?;
        let workspace = caller.workspace.id;
        let call = self.0.call(&caller.workspace);
        let maker = self.cards(&call, &[inviter.id]).await?.remove(&inviter.id);
        let now = self.0.now();
        let token = new_token::<32>().map_err(ApiError::internal)?;
        let scope = TenantScope::for_workspace(workspace);
        let txn = self.0.txn(&scope).await?;
        if !workspaces::hold(&txn, workspace).await? {
            return Err(ApiError::internal(GONE));
        }
        let asked = Membership {
            person: inviter.id,
            workspace,
        };
        if !owns(&txn, asked, inviter.own_workspace).await? {
            return Err(not_an_owner().into());
        }
        if store::invitations::count_open(&txn, workspace, now).await? >= MOST_OPEN {
            return Err(too_many_invitations().into());
        }
        let invitation = invitation::Model {
            id: self.0.ids().next(),
            workspace_id: workspace.uuid(),
            role: role.into(),
            token_digest: fingerprint(token.reveal()).to_vec(),
            created_by: Some(inviter.id.uuid()),
            created_at: now,
            ends_at: now + WORKS_FOR,
            accepted_by: None,
            accepted_at: None,
            revoked_at: None,
        };
        let row = store::invitations::add(&txn, invitation).await?;
        let entry = AuditEntry::by_caller(crate::INVITED, caller, Door::Api).about(row.id);
        let entry = entry.detail("role", word(role));
        self.0.audit().write(&txn, entry).await?;
        txn.commit().await?;
        let sent = Sent {
            row,
            maker: maker.map(named),
            user: None,
        };
        Ok((sent, token))
    }

    pub(crate) async fn invitations(&self, caller: &Principal) -> ApiResult<Vec<Sent>> {
        owner(caller)?;
        let txn = self.0.db().plain_txn().await?;
        let rows = store::invitations::list(&txn, caller.workspace.id).await?;
        txn.commit().await?;
        self.with_names(caller, rows).await
    }

    async fn with_names(
        &self,
        caller: &Principal,
        rows: Vec<invitation::Model>,
    ) -> ApiResult<Vec<Sent>> {
        let ids = rows
            .iter()
            .flat_map(|row| [row.created_by, row.accepted_by]);
        let ids: BTreeSet<PersonId> = ids.flatten().map(PersonId).collect();
        let ids: Vec<PersonId> = ids.into_iter().collect();
        let call = self.0.call(&caller.workspace);
        let cards = self.cards(&call, &ids).await?;
        let name = |id: Option<Uuid>| cards.get(&PersonId(id?)).cloned().map(named);
        let sent = rows.into_iter().map(|row| Sent {
            maker: name(row.created_by),
            user: name(row.accepted_by),
            row,
        });
        Ok(sent.collect())
    }

    /// The invitation after the change. One that is no longer open stays as it is.
    pub(crate) async fn revoke(&self, caller: &Principal, id: Uuid) -> ApiResult<Sent> {
        owner(caller)?;
        let workspace = caller.workspace.id;
        let txn = self.0.db().plain_txn().await?;
        let revoked = store::invitations::revoke(&txn, workspace, id, self.0.now()).await?;
        let found = match revoked {
            Some(revoked) => Some(revoked),
            None => store::invitations::find(&txn, workspace, id).await?,
        };
        txn.commit().await?;
        let row = found.ok_or_else(no_invitation)?;
        let sent = self.with_names(caller, vec![row]).await?;
        Ok(sent.into_iter().next().ok_or_else(no_invitation)?)
    }

    pub(crate) async fn preview(&self, caller: &Principal, token: &str) -> ApiResult<Offer> {
        let guest = caller.person_or(NO_PERSON)?.id;
        let Opened {
            invitation,
            workspace,
            maker,
        } = self.behind(caller, token).await?;
        let txn = self.0.db().plain_txn().await?;
        if !made_by_an_owner(&txn, &maker, workspace.id).await? {
            return Err(link_is_spent().into());
        }
        txn.commit().await?;
        let call = self.0.call(&caller.workspace);
        let here = std::slice::from_ref(&workspace);
        let mut owners = self.owner_names(&call, here).await?;
        let guest = self.cards(&call, &[guest]).await?.into_values().next();
        Ok(Offer {
            role: invitation.role.into(),
            ends_at: invitation.ends_at,
            sent_by: named(maker),
            owner: owners.remove(&workspace.id),
            guest: guest.map(named),
            workspace,
        })
    }

    /// The workspace joined and the role in it. Whoever joined with this link before is answered that again, because the
    /// first answer may have been lost on its way.
    pub(crate) async fn accept(
        &self,
        caller: &Principal,
        token: &str,
    ) -> ApiResult<(Workspace, Role)> {
        let person = caller.person_or(NO_PERSON)?;
        let joined = self.accept_once(caller, person, token).await;
        if joined.is_ok() {
            return joined;
        }
        match self.joined_with(person.id, token).await? {
            Some(before) => Ok(before),
            None => joined,
        }
    }

    /// What this person joined with this link, as far as they are still in it.
    async fn joined_with(
        &self,
        person: PersonId,
        token: &str,
    ) -> Result<Option<(Workspace, Role)>, DbErr> {
        let txn = self.0.db().plain_txn().await?;
        let used = store::invitations::used_by(&txn, fingerprint(token), person).await?;
        let Some(used) = used else {
            return Ok(None);
        };
        let workspace = WorkspaceId(used.workspace_id);
        let role = store::members::role(&txn, Membership { person, workspace }).await?;
        let workspace = workspaces::by_id(&txn, workspace).await?;
        txn.commit().await?;
        Ok(workspace.zip(role))
    }

    /// Whoever is refused for another reason than the link can pass it on.
    async fn accept_once(
        &self,
        caller: &Principal,
        person: &Person,
        token: &str,
    ) -> ApiResult<(Workspace, Role)> {
        let Opened {
            invitation,
            workspace,
            maker,
        } = self.behind(caller, token).await?;
        if workspace.id == person.own_workspace {
            return Err(own_workspace().into());
        }
        let scope = TenantScope::for_workspace(workspace.id);
        let txn = self.0.txn(&scope).await?;
        // From here on nobody changes the people of the workspace, so whoever made the link still owns it below.
        if !workspaces::hold(&txn, workspace.id).await? {
            return Err(link_is_spent().into());
        }
        self.join(&txn, person, &invitation, &maker).await?;
        let role = invitation.role.into();
        let entry = about(crate::JOINED, caller, person.id);
        let entry = entry
            .detail("role", word(role))
            .detail("invitation", invitation.id.to_string());
        self.0.audit().write(&txn, entry).await?;
        txn.commit().await?;
        Ok((workspace, role))
    }

    /// Uses the link up and writes the member down.
    async fn join(
        &self,
        txn: &Txn,
        person: &Person,
        invitation: &invitation::Model,
        maker: &PersonCard,
    ) -> ApiResult<()> {
        let now = self.0.now();
        let workspace = WorkspaceId(invitation.workspace_id);
        let asked = Membership {
            person: person.id,
            workspace,
        };
        if store::members::role(txn, asked).await?.is_some() {
            return Err(member_already().into());
        }
        if !made_by_an_owner(txn, maker, workspace).await? {
            return Err(link_is_spent().into());
        }
        if !store::invitations::accept(txn, workspace, invitation.id, person.id, now).await? {
            return Err(link_is_spent().into());
        }
        let joined = member::Model {
            workspace_id: workspace.uuid(),
            person_id: person.id.uuid(),
            role: invitation.role,
            invited_by: invitation.created_by,
            created_at: now,
        };
        // They may have used another link at the same moment.
        if !store::members::add(txn, joined).await? {
            return Err(member_already().into());
        }
        Ok(())
    }

    /// The open invitation behind a link. It ends with the person who made it. The transaction ends before `identity` is
    /// asked, which takes its connections from the same pool.
    async fn behind(&self, caller: &Principal, token: &str) -> ApiResult<Opened> {
        let digest = fingerprint(token);
        let txn = self.0.db().plain_txn().await?;
        let found = store::invitations::behind(&txn, digest, self.0.now()).await?;
        let invitation = found.ok_or_else(link_is_spent)?;
        let workspace = WorkspaceId(invitation.workspace_id);
        let workspace = workspaces::by_id(&txn, workspace).await?;
        txn.commit().await?;
        let maker = invitation.created_by.map(PersonId);
        let call = self.0.call(&caller.workspace);
        let makers = self.cards(&call, maker.as_slice()).await?;
        Ok(Opened {
            invitation,
            workspace: workspace.ok_or_else(link_is_spent)?,
            maker: makers.into_values().next().ok_or_else(link_is_spent)?,
        })
    }
}

/// An open invitation with what is known around it.
struct Opened {
    invitation: invitation::Model,
    workspace: Workspace,
    maker: PersonCard,
}

async fn made_by_an_owner(
    txn: &Txn,
    maker: &PersonCard,
    workspace: WorkspaceId,
) -> Result<bool, DbErr> {
    let asked = Membership {
        person: maker.id,
        workspace,
    };
    owns(txn, asked, maker.own_workspace.id).await
}

fn named(card: PersonCard) -> OwnerName {
    OwnerName {
        name: card.name,
        email: card.email,
    }
}

#[cfg(test)]
mod tests;
