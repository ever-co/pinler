// SPDX-License-Identifier: Apache-2.0
//! The drafts of a template, one in each of its languages.

mod keep;
mod stored;
mod tidy;

pub(crate) use keep::{Kept, begin, keep, put_away};
pub(crate) use stored::StoredWords;

use std::collections::BTreeSet;

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder as _, QuerySelect as _};

use crate::tables::text;

/// How many languages one template has.
pub(crate) const MOST_LANGUAGES: u64 = 20;

/// The draft of a template in a language.
pub(crate) async fn find(
    txn: &TenantTxn,
    item: Uuid,
    language: &str,
) -> Result<Option<text::Model>, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let found = text::Entity::find_by_id((workspace, item, language.to_owned()));
    found.one(txn.conn()).await
}

/// The drafts of a template, in the order of their languages.
pub(crate) async fn all(txn: &TenantTxn, item: Uuid) -> Result<Vec<text::Model>, DbErr> {
    let drafts = text::Entity::find()
        .filter(text::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(text::Column::ItemId.eq(item))
        .order_by_asc(text::Column::Language);
    drafts.all(txn.conn()).await
}

/// The versions of a template that are in use, one for each language that has one.
pub(crate) async fn in_use(txn: &TenantTxn, item: Uuid) -> Result<BTreeSet<Uuid>, DbErr> {
    let in_use = text::Entity::find()
        .select_only()
        .column(text::Column::ApprovedVersionId)
        .filter(text::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(text::Column::ItemId.eq(item))
        .filter(text::Column::ApprovedVersionId.is_not_null());
    let in_use: Vec<Uuid> = in_use.into_tuple().all(txn.conn()).await?;
    Ok(in_use.into_iter().collect())
}

/// How many languages a template has.
pub(crate) async fn count(txn: &TenantTxn, item: Uuid) -> Result<u64, DbErr> {
    let drafts = text::Entity::find()
        .filter(text::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(text::Column::ItemId.eq(item));
    drafts.count(txn.conn()).await
}
