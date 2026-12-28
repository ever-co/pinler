// SPDX-License-Identifier: Apache-2.0
//! Keys a person makes for another program. A key works in the workspace that is theirs when they make it.

use ever_pinler_core::id::{KeyId, PersonId, WorkspaceId};
use ever_pinler_core::principal::CallerKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::DbErr;
use ever_pinler_events::{Actor, AuditEntry, Door};
use ever_pinler_http::{ApiError, ApiResult};
use ever_pinler_identity_api::PersonCard;
use ever_pinler_vault::{fingerprint, new_token};
use ever_pinler_workspaces_api::{IntegrationKey, KeyDigest, KeyScope};
use serde_json::Map;
use time::{Duration, OffsetDateTime};

use crate::KEY_APPROVAL;
use crate::refusals::{key_ended, no_key};
use crate::service::WorkspacesService;
use crate::store;
use crate::tables::key;

/// Every key begins with it, those of the operator too.
const MARK: &str = "pnl_";

/// A key to make.
pub(crate) struct NewKey {
    pub(crate) name: String,
    pub(crate) scope: KeyScope,
    pub(crate) days: u16,
}

impl WorkspacesService {
    /// The key as it is stored, and its text, which nobody can read again.
    pub(crate) async fn issue_key(
        &self,
        person: &PersonCard,
        wanted: NewKey,
    ) -> ApiResult<(key::Model, Secret)> {
        let random = new_token::<32>().map_err(ApiError::internal)?;
        let text = Secret::new(format!("{MARK}{}", random.reveal()));
        let workspace = person.own_workspace.id;
        let now = self.0.now();
        let key = key::Model {
            id: self.0.ids().next(),
            workspace_id: workspace.uuid(),
            person_id: person.id.uuid(),
            name: wanted.name,
            scope: wanted.scope.into(),
            created_at: now,
            ends_at: now + Duration::days(wanted.days.into()),
            revoked_at: None,
            approval_by: None,
        };
        let digest = KeyDigest(fingerprint(text.reveal()));
        let scope = TenantScope::for_workspace(workspace);
        let txn = self.0.txn(&scope).await?;
        let added = store::keys::add(&txn, key, digest).await?;
        txn.commit().await?;
        Ok((added, text))
    }

    /// Every key a person made, the newest first, also those of a workspace that was theirs before.
    pub(crate) async fn keys_of(&self, person: PersonId) -> ApiResult<Vec<key::Model>> {
        let txn = self.0.db().plain_txn().await?;
        let workspaces = store::keys::workspaces_of(&txn, person).await?;
        txn.commit().await?;
        let mut keys = Vec::new();
        for workspace in workspaces {
            keys.extend(self.keys_in(workspace, person).await?);
        }
        keys.sort_by_key(|key| std::cmp::Reverse((key.created_at, key.id)));
        Ok(keys)
    }

    async fn keys_in(
        &self,
        workspace: WorkspaceId,
        person: PersonId,
    ) -> Result<Vec<key::Model>, DbErr> {
        let scope = TenantScope::for_workspace(workspace);
        store::keys::made_by(&self.0.txn(&scope).await?, person).await
    }

    /// A key of somebody else is answered like one that does not exist.
    pub(crate) async fn revoke_key(&self, person: PersonId, id: KeyId) -> ApiResult<()> {
        let txn = self.0.db().plain_txn().await?;
        let workspace = store::keys::workspace_of(&txn, person, id).await?;
        txn.commit().await?;
        let scope = TenantScope::for_workspace(workspace.ok_or_else(no_key)?);
        let txn = self.0.txn(&scope).await?;
        if !store::keys::revoke(&txn, person, id, self.0.now()).await? {
            return Err(no_key().into());
        }
        Ok(txn.commit().await?)
    }

    /// Lets a key approve in the name of its owner, or takes that back, with an entry in the record of changes. One that
    /// opens nothing any more gets no right.
    pub(crate) async fn let_approve(
        &self,
        owner: &PersonCard,
        id: KeyId,
        may_approve: bool,
    ) -> ApiResult<key::Model> {
        let txn = self.0.db().plain_txn().await?;
        let workspace = store::keys::workspace_of(&txn, owner.id, id).await?;
        txn.commit().await?;
        let scope = TenantScope::for_workspace(workspace.ok_or_else(no_key)?);
        let txn = self.0.txn(&scope).await?;
        let mut key = store::keys::find(&txn, id).await?.ok_or_else(no_key)?;
        if may_approve && !opens(&key, owner, self.0.now()) {
            return Err(key_ended().into());
        }
        let by = may_approve.then_some(owner.id);
        if store::keys::set_approval(&txn, id, by).await? {
            key.approval_by = by.map(PersonId::uuid);
            let entry = approval_entry(owner.id, id).detail("mayApprove", may_approve);
            self.0.audit().write(&txn, entry).await?;
        }
        txn.commit().await?;
        Ok(key)
    }
}

/// Whether a request with this key gets in: it is open, and its workspace still belongs to its person.
fn opens(key: &key::Model, owner: &PersonCard, now: OffsetDateTime) -> bool {
    let is_here = key.workspace_id == owner.own_workspace.id.uuid();
    is_here && IntegrationKey::from(key.clone()).is_open(now)
}

fn approval_entry(owner: PersonId, key: KeyId) -> AuditEntry {
    let actor = Actor::Caller {
        kind: CallerKind::Account,
        person: Some(owner),
        key: None,
    };
    AuditEntry {
        entry_type: KEY_APPROVAL,
        actor,
        door: Door::Api,
        record: Some(key.uuid()),
        details: Map::new(),
    }
}

#[cfg(test)]
mod tests;
