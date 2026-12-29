// SPDX-License-Identifier: Apache-2.0
//! What an owner does with the people of a workspace, and how somebody leaves it.

use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::name::AuditType;
use ever_pinler_core::principal::{Person, Principal, Role};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn, Txn, workspaces};
use ever_pinler_events::{AuditEntry, Door};
use ever_pinler_http::ApiResult;
use ever_pinler_workspaces_api::{Member, Membership};

use crate::refusals::{NO_PERSON, last_owner, no_member, not_an_owner};
use crate::service::{WorkspacesService, member_of};
use crate::store;

/// The person who calls, when they own the workspace they work in.
pub(crate) fn owner(caller: &Principal) -> Result<&Person, Problem> {
    let person = caller.person_or(NO_PERSON)?;
    if person.role == Role::Owner {
        return Ok(person);
    }
    Err(not_an_owner())
}

/// Whether the person owns the workspace: it is their own, or they joined it and were made an owner. Asked while the
/// workspace is held, because the role a request came with may be gone by then.
pub(crate) async fn owns(
    txn: &Txn,
    asked: Membership,
    own_workspace: WorkspaceId,
) -> Result<bool, DbErr> {
    if asked.workspace == own_workspace {
        return Ok(true);
    }
    let role = store::members::role(txn, asked).await?;
    Ok(role == Some(Role::Owner))
}

/// An entry about somebody in the workspace. It holds ids only.
pub(crate) fn about(entry_type: AuditType, caller: &Principal, person: PersonId) -> AuditEntry {
    AuditEntry::by_caller(entry_type, caller, Door::Api).about(person.uuid())
}

impl WorkspacesService {
    /// The workspace of the caller, held until the transaction ends, so of two owners who change the people at the same
    /// moment the second finds what the first one did.
    async fn as_owner(&self, caller: &Principal) -> ApiResult<TenantTxn> {
        let me = owner(caller)?;
        let workspace = caller.workspace.id;
        let txn = self.held(workspace).await?;
        let asked = Membership {
            person: me.id,
            workspace,
        };
        if !owns(&txn, asked, me.own_workspace).await? {
            return Err(not_an_owner().into());
        }
        Ok(txn)
    }

    /// Whether the workspace came with a person, by sign-up or by the operator. That person owns it for good, so everybody
    /// else may go. Asked before the transaction, because `identity` takes its connections from the same pool.
    async fn has_founder(&self, caller: &Principal) -> ApiResult<bool> {
        let call = self.0.call(&caller.workspace);
        let people = self.people().await?;
        let founders = people.owners_of(&call, vec![caller.workspace.id]).await?;
        Ok(!founders.is_empty())
    }

    async fn held(&self, workspace: WorkspaceId) -> ApiResult<TenantTxn> {
        let scope = TenantScope::for_workspace(workspace);
        let txn = self.0.txn(&scope).await?;
        if !workspaces::hold(&txn, workspace).await? {
            return Err(no_member().into());
        }
        Ok(txn)
    }

    /// The new role counts from now on, also for what the person did before: the links an owner made let nobody in once
    /// they are no owner any more.
    pub(crate) async fn change_role(
        &self,
        caller: &Principal,
        person: PersonId,
        role: Role,
    ) -> ApiResult<Member> {
        let steps_down = owner(caller)?.id == person && role != Role::Owner;
        let workspace = caller.workspace.id;
        let call = self.0.call(&caller.workspace);
        let card = self.cards(&call, &[person]).await?.remove(&person);
        let card = card.ok_or_else(no_member)?;
        if card.own_workspace.id == workspace {
            return Err(no_member().into());
        }
        let must_stay = steps_down && !self.has_founder(caller).await?;
        let asked = Membership { person, workspace };
        let txn = self.as_owner(caller).await?;
        let before = store::members::role(&txn, asked).await?;
        let before = before.ok_or_else(no_member)?;
        if must_stay && !store::members::has_other_owner(&txn, asked).await? {
            return Err(last_owner().into());
        }
        let changed = store::members::change_role(&txn, asked, role.into()).await?;
        let changed = changed.ok_or_else(no_member)?;
        if role != Role::Owner {
            store::invitations::revoke_of(&txn, asked, self.0.now()).await?;
        }
        if role != before {
            let entry = about(crate::ROLE_CHANGED, caller, person);
            let entry = entry.detail("from", word(before)).detail("to", word(role));
            self.0.audit().write(&txn, entry).await?;
        }
        txn.commit().await?;
        let joined_at = Some(changed.created_at);
        Ok(member_of(card, changed.role.into(), joined_at))
    }

    /// An owner removes anyone who joined, and anyone who joined may leave. The person whose own workspace it is does
    /// neither, also when they had joined it before the operator gave it to them. The only owner of a workspace that came
    /// with nobody stays too. The links the person made end with them.
    pub(crate) async fn remove(&self, caller: &Principal, person: PersonId) -> ApiResult<()> {
        let is_leaving = caller.person_or(NO_PERSON)?.id == person;
        if !is_leaving {
            owner(caller)?;
        }
        let workspace = caller.workspace.id;
        let call = self.0.call(&caller.workspace);
        let card = self.cards(&call, &[person]).await?.remove(&person);
        if card.is_some_and(|card| card.own_workspace.id == workspace) {
            return Err(no_member().into());
        }
        let must_stay = is_leaving && !self.has_founder(caller).await?;
        let (txn, entry_type) = if is_leaving {
            (self.held(workspace).await?, crate::LEFT)
        } else {
            (self.as_owner(caller).await?, crate::REMOVED)
        };
        let asked = Membership { person, workspace };
        let role = store::members::role(&txn, asked).await?;
        let role = role.ok_or_else(no_member)?;
        if must_stay && role == Role::Owner && !store::members::has_other_owner(&txn, asked).await?
        {
            return Err(last_owner().into());
        }
        store::members::remove(&txn, asked).await?;
        store::invitations::revoke_of(&txn, asked, self.0.now()).await?;
        let entry = about(entry_type, caller, person);
        self.0.audit().write(&txn, entry).await?;
        Ok(txn.commit().await?)
    }
}

/// How a role is written in an entry.
pub(crate) const fn word(role: Role) -> &'static str {
    match role {
        Role::Owner => "owner",
        Role::Editor => "editor",
        Role::Viewer => "viewer",
    }
}
