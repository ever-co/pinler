// SPDX-License-Identifier: Apache-2.0
//! Templates held until the end of a transaction. Two changes at once then come one after the other, and the second one
//! sees what the first one did.

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::Expr;
use sea_orm::{QueryOrder as _, QuerySelect as _, UpdateMany};

use crate::tables::item;

/// Writes the names of templates as they are, which holds their rows.
fn held(txn: &TenantTxn) -> UpdateMany<item::Entity> {
    item::Entity::update_many()
        .col_expr(item::Column::Name, Expr::col(item::Column::Name))
        .filter(item::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
}

/// Holds these templates and answers them as they are now, without those that are gone.
pub(crate) async fn hold_each(txn: &TenantTxn, ids: &[Uuid]) -> Result<Vec<item::Model>, DbErr> {
    let mut held = Vec::new();
    for id in in_order(ids) {
        let one = self::held(txn).filter(item::Column::Id.eq(id));
        held.extend(one.exec_with_returning(txn.conn()).await?);
    }
    Ok(held)
}

/// Everybody holds several templates one after the other by their ids, so two calls never wait for each other.
fn in_order(ids: &[Uuid]) -> Vec<Uuid> {
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    ids
}

/// Holds a template of this project and answers it as it is now.
pub(crate) async fn hold_in(
    txn: &TenantTxn,
    project: ProjectId,
    id: Uuid,
) -> Result<Option<item::Model>, DbErr> {
    let held = held(txn)
        .filter(item::Column::ProjectId.eq(project.uuid()))
        .filter(item::Column::Id.eq(id));
    let held = held.exec_with_returning(txn.conn()).await?;
    Ok(held.into_iter().next())
}

/// Holds these templates of a project and answers them in the order of `ids`. One that is not there is left out.
pub(crate) async fn hold_all(
    txn: &TenantTxn,
    project: ProjectId,
    ids: &[Uuid],
) -> Result<Vec<item::Model>, DbErr> {
    let mut held = Vec::new();
    for id in in_order(ids) {
        held.extend(hold_in(txn, project, id).await?);
    }
    held.sort_by_key(|row| ids.iter().position(|id| *id == row.id));
    Ok(held)
}

/// Holds the next templates of a project that are not archived, by their ids.
pub(crate) async fn hold_after(
    txn: &TenantTxn,
    project: ProjectId,
    after: Option<Uuid>,
    limit: u32,
) -> Result<Vec<item::Model>, DbErr> {
    let mut next = item::Entity::find()
        .select_only()
        .column(item::Column::Id)
        .filter(item::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(item::Column::ProjectId.eq(project.uuid()))
        .filter(item::Column::ArchivedAt.is_null())
        .order_by_asc(item::Column::Id)
        .limit(u64::from(limit));
    if let Some(after) = after {
        next = next.filter(item::Column::Id.gt(after));
    }
    let ids: Vec<Uuid> = next.into_tuple().all(txn.conn()).await?;
    let held = held(txn).filter(item::Column::Id.is_in(ids));
    let mut held = held.exec_with_returning(txn.conn()).await?;
    held.sort_by_key(|item| item.id);
    Ok(held)
}
