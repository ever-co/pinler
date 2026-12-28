// SPDX-License-Identifier: Apache-2.0
//! The brand terms an owner saved for a project.

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::QueryOrder;
use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::workspace;
use crate::domain::brand::key_of;
use crate::tables::setup::brand_term;

/// The terms of a project, in the order they were saved.
pub(crate) async fn saved_terms(txn: &TenantTxn, project: Uuid) -> Result<Vec<String>, DbErr> {
    let rows = brand_term::Entity::find()
        .filter(brand_term::Column::WorkspaceId.eq(workspace(txn)))
        .filter(brand_term::Column::ProjectId.eq(project))
        .order_by_asc(brand_term::Column::CreatedAt)
        .order_by_asc(brand_term::Column::Id)
        .all(txn.conn())
        .await?;
    Ok(rows.into_iter().map(|row| row.term).collect())
}

/// Replaces the terms of a project. An empty list goes back to the terms made from its name and domain.
pub(crate) async fn save_terms(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    project: Uuid,
    terms: &[String],
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    brand_term::Entity::delete_many()
        .filter(brand_term::Column::WorkspaceId.eq(workspace(txn)))
        .filter(brand_term::Column::ProjectId.eq(project))
        .exec(txn.conn())
        .await?;
    for (place, term) in terms.iter().enumerate() {
        let order = time::Duration::microseconds(i64::try_from(place).unwrap_or(i64::MAX));
        brand_term::ActiveModel {
            id: Set(ids.next()),
            workspace_id: Set(workspace(txn)),
            project_id: Set(project),
            term: Set(term.clone()),
            term_key: Set(key_of(term)),
            created_at: Set(now + order),
            updated_at: Set(now),
        }
        .insert(txn.conn())
        .await?;
    }
    Ok(())
}
