// SPDX-License-Identifier: Apache-2.0
//! The keys a workspace signs addresses with. This file alone reads and writes their table.
//!
//! A workspace has one key for new addresses, made when the first one is signed. When another workspace moves in, its keys
//! come along, so an answer to a mail it sent before still finds its conversation.

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_db::{DbErr, TenantTxn, Txn, page_of};
use ever_pinler_module_api::{ExportSink, ModuleContext, PlanError};
use ever_pinler_vault::{Sealed, SealedFor, VaultError, new_token};
use hmac::{Hmac, KeyInit as _, Mac as _};
use sea_orm::ActiveValue::Set;
use sea_orm::Condition;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use sha2::Sha256;

use crate::tables::{KEYS, key};

/// What a key is sealed for. It never changes, or no answer would find its conversation by an address any more.
const REPLY_ADDRESS: &str = "inbox.reply-address";

const fn sealed_for(workspace: WorkspaceId) -> SealedFor {
    SealedFor::workspace(workspace, REPLY_ADDRESS)
}

/// Why a workspace has no keys.
#[derive(Debug, thiserror::Error)]
pub(crate) enum NoKeys {
    /// The database did not answer.
    #[error(transparent)]
    Database(#[from] DbErr),
    /// A key does not open, or this installation has none to seal with.
    #[error("a key of the inbox: {0}")]
    Vault(#[from] VaultError),
    /// What was sealed is no key.
    #[error("a key of the inbox is none")]
    NotOne,
}

impl From<NoKeys> for PlanError {
    fn from(error: NoKeys) -> Self {
        Self::new(error)
    }
}

/// One key.
#[derive(Clone)]
pub(crate) struct Key {
    /// Its number, which stands in the address.
    pub(crate) number: u16,
    mac: Hmac<Sha256>,
}

impl Key {
    fn open(cx: &ModuleContext, row: key::Model) -> Result<Self, NoKeys> {
        let sealed_for = sealed_for(WorkspaceId(row.workspace_id));
        let secret = cx.vault().open(&sealed_for, &Sealed(row.sealed))?;
        let mac = Hmac::<Sha256>::new_from_slice(secret.reveal().as_bytes());
        Ok(Self {
            number: u16::try_from(row.number).map_err(|_| NoKeys::NotOne)?,
            mac: mac.map_err(|_| NoKeys::NotOne)?,
        })
    }

    /// The first bytes of the mark of a value.
    pub(crate) fn sign<const LENGTH: usize>(&self, value: &[u8]) -> [u8; LENGTH] {
        let whole = self.mac.clone().chain_update(value).finalize().into_bytes();
        std::array::from_fn(|place| whole.get(place).copied().unwrap_or_default())
    }

    /// Whether these are the first bytes of the mark of a value. It takes as long for a wrong one as for the right one.
    pub(crate) fn signed(&self, value: &[u8], first: &[u8]) -> bool {
        let mac = self.mac.clone().chain_update(value);
        mac.verify_truncated_left(first).is_ok()
    }
}

#[cfg(test)]
impl Key {
    /// A key a test makes up.
    pub(crate) fn made_up(number: u16, secret: &[u8]) -> Self {
        let mac = Hmac::<Sha256>::new_from_slice(secret).expect("a key of any length");
        Self { number, mac }
    }
}

/// The key for new addresses, made when the workspace has none.
pub(crate) async fn for_new(cx: &ModuleContext, txn: &TenantTxn) -> Result<Key, NoKeys> {
    if let Some(row) = used_for_new(txn).await? {
        return Key::open(cx, row);
    }
    let workspace = txn.scope().workspace();
    let secret = new_token::<32>()?;
    let row = key::ActiveModel {
        workspace_id: Set(workspace.uuid()),
        number: Set(random_number()?),
        sealed: Set(cx.vault().seal(&sealed_for(workspace), &secret)?.0),
        used_for_new: Set(true),
        made_at: Set(cx.now()),
    };
    // Of two first addresses at once the second waits for the first here, and then takes its key.
    let once = OnConflict::new().do_nothing().to_owned();
    key::Entity::insert(row)
        .on_conflict(once)
        .exec_without_returning(txn.conn())
        .await?;
    Key::open(cx, used_for_new(txn).await?.ok_or(NoKeys::NotOne)?)
}

/// The keys with these numbers, as far as the workspace has them and they open. An answer signed with one that does not is
/// still found by the mail it names, so a broken key stops no other mail.
pub(crate) async fn with_numbers(
    cx: &ModuleContext,
    txn: &TenantTxn,
    numbers: impl IntoIterator<Item = u16>,
) -> Result<Vec<Key>, DbErr> {
    let numbers: Vec<i32> = numbers.into_iter().map(i32::from).collect();
    if numbers.is_empty() {
        return Ok(Vec::new());
    }
    let found = key::Entity::find()
        .filter(key::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(key::Column::Number.is_in(numbers))
        .all(txn.conn())
        .await?;
    let open = |row: key::Model| {
        let number = row.number;
        let key = Key::open(cx, row);
        key.inspect_err(
            |error| tracing::error!(number, %error, "A key of the inbox does not open."),
        )
        .ok()
    };
    Ok(found.into_iter().filter_map(open).collect())
}

async fn used_for_new(txn: &TenantTxn) -> Result<Option<key::Model>, DbErr> {
    key::Entity::find()
        .filter(key::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(key::Column::UsedForNew.eq(true))
        .one(txn.conn())
        .await
}

fn random_number() -> Result<i32, NoKeys> {
    let mut bytes = [0; 2];
    getrandom::fill(&mut bytes).map_err(|_| VaultError::NoRandomness)?;
    Ok(i32::from(u16::from_be_bytes(bytes)))
}

/// The table as it leaves with a workspace: without the keys, which are worth nothing elsewhere.
pub(crate) async fn export(
    txn: &Txn,
    workspace: WorkspaceId,
    sink: &mut dyn ExportSink,
) -> Result<(), PlanError> {
    for page in 0.. {
        let rows = page_of(txn, &KEYS, workspace, "number", page).await?;
        if rows.is_empty() {
            break;
        }
        for mut row in rows {
            if let Some(row) = row.as_object_mut() {
                row.remove("sealed");
            }
            sink.row(&KEYS, row).await?;
        }
    }
    Ok(())
}

/// Gives the keys of one workspace to another, sealed again. One that has a key for new addresses goes on with it.
///
/// A number stands in addresses that are out in the world, so it cannot change. Where both have a key with the same number,
/// which is one case in 65,536, the one that moves in stays behind. The answers to its mails are still found by the number
/// of the mail they name.
pub(crate) async fn relocate(
    cx: &ModuleContext,
    txn: &Txn,
    from: WorkspaceId,
    to: WorkspaceId,
) -> Result<(), NoKeys> {
    use key::Column as C;
    let of = async |workspace: WorkspaceId| {
        let own = key::Entity::find().filter(C::WorkspaceId.eq(workspace.uuid()));
        own.all(txn.conn()).await
    };
    let there = of(to).await?;
    let has_one = there.iter().any(|key| key.used_for_new);
    for moving in of(from).await? {
        let this_one = Condition::all()
            .add(C::WorkspaceId.eq(from.uuid()))
            .add(C::Number.eq(moving.number));
        if there.iter().any(|key| key.number == moving.number) {
            let left = key::Entity::delete_many().filter(this_one);
            left.exec(txn.conn()).await?;
            continue;
        }
        let (before, after) = (sealed_for(from), sealed_for(to));
        let sealed = cx.vault().reseal(&Sealed(moving.sealed), &before, &after)?;
        key::Entity::update_many()
            .col_expr(C::WorkspaceId, Expr::value(to.uuid()))
            .col_expr(C::Sealed, Expr::value(sealed.0))
            .col_expr(C::UsedForNew, Expr::value(moving.used_for_new && !has_one))
            .filter(this_one)
            .exec(txn.conn())
            .await?;
    }
    Ok(())
}
