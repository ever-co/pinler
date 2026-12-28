// SPDX-License-Identifier: Apache-2.0
//! The table of the module: what each workspace reserved, by month.

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, TableDecl, TenantTxn, Txn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, ExprTrait as _, OnConflict};
use sea_orm::{QueryOrder as _, UpdateMany};
use serde::Serialize;
use time::OffsetDateTime;

pub(crate) const MONTHS: TableName = TableName::from_static("usage_months");

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize)]
#[sea_orm(table_name = "usage_months")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    /// The month in UTC, such as `2026-12`.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) month: String,
    pub(crate) metered_runs: i64,
    /// What the runs of the month reserved beyond one unit each.
    pub(crate) additional_units: i64,
}

impl ActiveModelBehavior for ActiveModel {}

pub(crate) fn declared() -> Vec<TableDecl> {
    vec![TableDecl::workspace(MONTHS).entity(Entity)]
}

/// The month of a moment, in UTC.
pub(crate) fn month_of(now: OffsetDateTime) -> String {
    let now = now.to_offset(time::UtcOffset::UTC);
    format!("{:04}-{:02}", now.year(), u8::from(now.month()))
}

/// What the workspace of the transaction reserved in a month.
pub(crate) async fn read(txn: &TenantTxn, month: &str) -> Result<Option<Model>, DbErr> {
    let key = (txn.scope().workspace().uuid(), month.to_owned());
    Entity::find_by_id(key).one(txn.conn()).await
}

/// Counts one run of these units when they fit under the limit, and says whether they did. The row stays locked until
/// the transaction ends, so a second run waits for the first and counts on top of it.
pub(crate) async fn reserve(
    txn: &TenantTxn,
    month: &str,
    units: i64,
    limit: i64,
) -> Result<bool, DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let first = ActiveModel {
        workspace_id: Set(workspace),
        month: Set(month.to_owned()),
        metered_runs: Set(0),
        additional_units: Set(0),
    };
    Entity::insert(first)
        .on_conflict(OnConflict::new().do_nothing().to_owned())
        .exec_without_returning(txn.conn())
        .await?;
    let reserved = Expr::col(Column::MeteredRuns).add(Expr::col(Column::AdditionalUnits));
    let counted = add(1, units - 1)
        .filter(Column::WorkspaceId.eq(workspace))
        .filter(Column::Month.eq(month))
        .filter(reserved.lte(limit - units))
        .exec(txn.conn())
        .await?;
    Ok(counted.rows_affected == 1)
}

/// Adds to the counts of the rows the caller filters.
fn add(runs: i64, additional: i64) -> UpdateMany<Entity> {
    Entity::update_many()
        .col_expr(
            Column::MeteredRuns,
            Expr::col(Column::MeteredRuns).add(runs),
        )
        .col_expr(
            Column::AdditionalUnits,
            Expr::col(Column::AdditionalUnits).add(additional),
        )
}

/// Every month of a workspace, the oldest first.
pub(crate) async fn all_of(txn: &Txn, workspace: WorkspaceId) -> Result<Vec<Model>, DbErr> {
    Entity::find()
        .filter(Column::WorkspaceId.eq(workspace.uuid()))
        .order_by_asc(Column::Month)
        .all(txn.conn())
        .await
}

/// Gives the months of one workspace to another. A month both used counts what both reserved.
pub(crate) async fn relocate(txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), DbErr> {
    for row in all_of(txn, from).await? {
        let counted = add(row.metered_runs, row.additional_units)
            .filter(Column::WorkspaceId.eq(to.uuid()))
            .filter(Column::Month.eq(&row.month))
            .exec(txn.conn())
            .await?;
        if counted.rows_affected > 0 {
            row.delete(txn.conn()).await?;
            continue;
        }
        Entity::update_many()
            .col_expr(Column::WorkspaceId, Expr::value(to.uuid()))
            .filter(Column::WorkspaceId.eq(from.uuid()))
            .filter(Column::Month.eq(row.month))
            .exec(txn.conn())
            .await?;
    }
    Ok(())
}
