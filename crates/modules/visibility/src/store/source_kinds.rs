// SPDX-License-Identifier: Apache-2.0
//! The kinds a workspace gives to domains itself, for every project of it.

use std::collections::BTreeMap;

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use time::OffsetDateTime;

use crate::tables::setup::source_kind;

/// The kind of each domain a person of the workspace chose, for the domain and all names below it.
pub(crate) async fn own_kinds(txn: &TenantTxn) -> Result<BTreeMap<String, String>, DbErr> {
    let rows = source_kind::Entity::find()
        .filter(source_kind::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .all(txn.conn())
        .await?;
    let named = rows.into_iter().map(|row| {
        let domain = row.domain_pattern.trim_start_matches("*.").to_owned();
        (domain, row.kind)
    });
    Ok(named.collect())
}

/// Gives a domain a kind, or takes the own one away.
pub(crate) async fn set_kind(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    domain: &str,
    kind: Option<String>,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let Some(kind) = kind else {
        source_kind::Entity::delete_many()
            .filter(source_kind::Column::WorkspaceId.eq(workspace))
            .filter(
                source_kind::Column::DomainPattern
                    .is_in([domain.to_owned(), format!("*.{domain}")]),
            )
            .exec(txn.conn())
            .await?;
        return Ok(());
    };
    let again = OnConflict::columns([
        source_kind::Column::WorkspaceId,
        source_kind::Column::DomainPattern,
    ])
    .update_columns([source_kind::Column::Kind, source_kind::Column::UpdatedAt])
    .to_owned();
    source_kind::Entity::insert(source_kind::ActiveModel {
        id: Set(ids.next()),
        workspace_id: Set(workspace),
        domain_pattern: Set(domain.to_owned()),
        kind: Set(kind),
        created_at: Set(now),
        updated_at: Set(now),
    })
    .on_conflict(again)
    .exec_without_returning(txn.conn())
    .await?;
    Ok(())
}
