// SPDX-License-Identifier: Apache-2.0
//! What the tables hold, read and held for a change. Every statement names its workspace.

pub(crate) mod conversations;
pub(crate) mod covered;
pub(crate) mod messages;

use ever_pinler_core::name::{ModuleId, RecordKind};
use ever_pinler_core::record::RecordRef;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::prelude::Uuid;

/// The workspace a transaction is for.
pub(crate) const fn workspace(txn: &TenantTxn) -> Uuid {
    txn.scope().workspace().uuid()
}

/// The record three columns name.
pub(crate) fn record(module: &str, kind: &str, id: Uuid) -> Result<RecordRef, DbErr> {
    let module = ModuleId::parse(module).map_err(|error| DbErr::Type(error.to_string()))?;
    let kind = RecordKind::parse(kind).map_err(|error| DbErr::Type(error.to_string()))?;
    Ok(RecordRef::new(module, kind, id))
}
