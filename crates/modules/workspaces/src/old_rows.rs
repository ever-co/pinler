// SPDX-License-Identifier: Apache-2.0
//! The keys and invitation links of the old product, copied in once at the switch so that they still open what they
//! opened. The old product stored their SHA-256 as 64 characters of hex; these tables hold the 32 bytes, so the copy reads
//! the hex back into bytes. A row whose digest is no such text is refused, never copied with a digest nothing matches.

use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::principal::Role;
use ever_pinler_db::Txn;
use ever_pinler_module_api::PlanError;
use ever_pinler_vault::old_fingerprint;
use ever_pinler_workspaces_api::KeyScope;
use sea_orm::ActiveModelTrait as _;
use sea_orm::ActiveValue::Set;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::tables::{digest, invitation, key};

/// A row of the old `account_integration_keys`, with the ids of the person and the workspace as they are now.
#[derive(Debug, Clone)]
pub struct OldKey {
    /// Its id, kept.
    pub id: Uuid,
    /// The workspace of the old `tenant`.
    pub workspace: WorkspaceId,
    /// The person of the old `user_id`.
    pub person: PersonId,
    /// Its name.
    pub name: String,
    /// What it may do.
    pub scope: KeyScope,
    /// Its old `digest`: the SHA-256 of the key in hex.
    pub digest: String,
    /// When it was made.
    pub created_at: OffsetDateTime,
    /// Its old `expires_at`.
    pub ends_at: OffsetDateTime,
    /// When it was first revoked.
    pub revoked_at: Option<OffsetDateTime>,
}

/// A row of the old `workspace_invitations`, with the ids of people and the workspace as they are now.
#[derive(Debug, Clone)]
pub struct OldInvitation {
    /// Its id, kept.
    pub id: Uuid,
    /// The workspace of the old `tenant`.
    pub workspace: WorkspaceId,
    /// The role it gives.
    pub role: Role,
    /// Its old `token_hash`: the SHA-256 of the token in the link, in hex.
    pub token_hash: String,
    /// Who made it, while that person exists.
    pub created_by: Option<PersonId>,
    /// When it was made.
    pub created_at: OffsetDateTime,
    /// Its old `expires_at`.
    pub ends_at: OffsetDateTime,
    /// Who used it, while that person exists.
    pub accepted_by: Option<PersonId>,
    /// When it was used.
    pub accepted_at: Option<OffsetDateTime>,
    /// When it was taken back.
    pub revoked_at: Option<OffsetDateTime>,
}

fn raw(hex: &str, what: &str, id: Uuid) -> Result<Vec<u8>, PlanError> {
    let bytes = old_fingerprint(hex)
        .ok_or_else(|| PlanError::new(format!("the {what} of {id} is no SHA-256 in hex")))?;
    Ok(bytes.to_vec())
}

/// Copies an old key with its digest. Run by the owner of the tables, in the transaction of the whole copy.
pub async fn copy_old_key(txn: &Txn, old: OldKey) -> Result<(), PlanError> {
    let digest = raw(&old.digest, "digest", old.id)?;
    let row = key::ActiveModel {
        id: Set(old.id),
        workspace_id: Set(old.workspace.uuid()),
        person_id: Set(old.person.uuid()),
        name: Set(old.name),
        scope: Set(old.scope.into()),
        created_at: Set(old.created_at),
        ends_at: Set(old.ends_at),
        revoked_at: Set(old.revoked_at),
        approval_by: Set(None),
    };
    row.insert(txn.conn()).await?;
    let line = digest::ActiveModel {
        digest: Set(digest),
        key_id: Set(old.id),
        workspace_id: Set(old.workspace.uuid()),
        person_id: Set(old.person.uuid()),
    };
    line.insert(txn.conn()).await?;
    Ok(())
}

/// Copies an old invitation with the digest of its link. Run by the owner of the tables, in the transaction of the whole
/// copy.
pub async fn copy_old_invitation(txn: &Txn, old: OldInvitation) -> Result<(), PlanError> {
    let token_digest = raw(&old.token_hash, "token hash", old.id)?;
    let row = invitation::ActiveModel {
        id: Set(old.id),
        workspace_id: Set(old.workspace.uuid()),
        role: Set(old.role.into()),
        token_digest: Set(token_digest),
        created_by: Set(old.created_by.map(PersonId::uuid)),
        created_at: Set(old.created_at),
        ends_at: Set(old.ends_at),
        accepted_by: Set(old.accepted_by.map(PersonId::uuid)),
        accepted_at: Set(old.accepted_at),
        revoked_at: Set(old.revoked_at),
    };
    row.insert(txn.conn()).await?;
    Ok(())
}
