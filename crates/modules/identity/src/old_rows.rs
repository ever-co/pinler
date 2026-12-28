// SPDX-License-Identifier: Apache-2.0
//! The passwords of the old product, copied in once at the switch so that people sign in with the password they had.
//! The old product kept a hash in a form of its own; the copy writes it in the form of this server without loss. A row
//! whose hash is in no such form is refused, never copied with a hash no password fits.

use ever_pinler_core::id::PersonId;
use ever_pinler_db::Txn;
use ever_pinler_module_api::PlanError;
use sea_orm::ActiveModelTrait as _;
use sea_orm::ActiveValue::Set;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::formats::from_old_form;
use crate::tables::password;

/// A row of the old `auth_accounts` with the provider `credential`, with the id of the person as it is now.
#[derive(Debug, Clone)]
pub struct OldPassword {
    /// Its id, kept.
    pub id: Uuid,
    /// The person of the old `user_id`.
    pub person: PersonId,
    /// Its old `password`: the salt in hex, a colon, the hash in hex.
    pub hash: String,
    /// When it was made.
    pub created_at: OffsetDateTime,
    /// Its old `updated_at`.
    pub changed_at: OffsetDateTime,
}

/// Copies one old password.
pub async fn copy_old_password(txn: &Txn, old: OldPassword) -> Result<(), PlanError> {
    let id = old.id;
    let hash = from_old_form(&old.hash);
    let hash = hash.ok_or_else(|| {
        PlanError::new(format!(
            "the password of {id} is in no form the old product wrote"
        ))
    })?;
    let row = password::ActiveModel {
        id: Set(id),
        person_id: Set(old.person.uuid()),
        hash: Set(hash),
        created_at: Set(old.created_at),
        changed_at: Set(old.changed_at),
    };
    row.insert(txn.conn()).await?;
    Ok(())
}

#[cfg(test)]
mod tests;
