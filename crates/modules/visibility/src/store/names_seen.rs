// SPDX-License-Identifier: Apache-2.0
//! Since when the answers of a project set a name apart, so that "for the first time" can be said. The notes stay when
//! answers leave, and go with the project.

use std::collections::BTreeMap;

use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Alias, Expr, ExprTrait as _, OnConflict};
use sea_orm::{QueryOrder as _, QuerySelect as _};
use time::{Date, OffsetDateTime};

use crate::domain::caps::day_of;
use crate::tables::judged::name_seen;

/// The rows written in one statement.
const ROWS_AT_ONCE: usize = 500;

/// Notes the day each name was first set apart. A name that is known keeps its day unless this one is earlier.
pub(crate) async fn note(
    txn: &TenantTxn,
    ids: &dyn IdGenerator,
    project: Uuid,
    names: BTreeMap<String, Date>,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let day = name_seen::Column::FirstDay;
    let earlier = Expr::col((Alias::new("excluded"), day)).lt(Expr::col((name_seen::Entity, day)));
    let earliest = OnConflict::columns([
        name_seen::Column::WorkspaceId,
        name_seen::Column::ProjectId,
        name_seen::Column::NameKey,
    ])
    .update_columns([day, name_seen::Column::UpdatedAt])
    .action_and_where(earlier)
    .to_owned();
    let mut rows = names
        .into_iter()
        .map(|(name_key, first_day)| name_seen::ActiveModel {
            id: Set(ids.next()),
            workspace_id: Set(txn.scope().workspace().uuid()),
            project_id: Set(project),
            name_key: Set(name_key),
            first_day: Set(first_day),
            created_at: Set(now),
            updated_at: Set(now),
        })
        .peekable();
    while rows.peek().is_some() {
        let some: Vec<name_seen::ActiveModel> = rows.by_ref().take(ROWS_AT_ONCE).collect();
        name_seen::Entity::insert_many(some)
            .on_conflict(earliest.clone())
            .exec_without_returning(txn.conn())
            .await?;
    }
    Ok(())
}

/// The day since which the names of every answer that is read are noted; none before the first one.
pub(crate) async fn noted_since(txn: &TenantTxn, project: Uuid) -> Result<Option<Date>, DbErr> {
    let first = name_seen::Entity::find()
        .select_only()
        .column(name_seen::Column::CreatedAt)
        .filter(name_seen::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(name_seen::Column::ProjectId.eq(project))
        .order_by_asc(name_seen::Column::CreatedAt)
        .into_tuple::<OffsetDateTime>()
        .one(txn.conn())
        .await?;
    // Answers of that day may have been read before the first note.
    Ok(first.and_then(|first| day_of(first).next_day()))
}

/// The first day of each of these names that is known.
pub(crate) async fn first_days(
    txn: &TenantTxn,
    project: Uuid,
    names: Vec<String>,
) -> Result<BTreeMap<String, Date>, DbErr> {
    let known: Vec<(String, Date)> = name_seen::Entity::find()
        .select_only()
        .column(name_seen::Column::NameKey)
        .column(name_seen::Column::FirstDay)
        .filter(name_seen::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(name_seen::Column::ProjectId.eq(project))
        .filter(name_seen::Column::NameKey.is_in(names))
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(known.into_iter().collect())
}
