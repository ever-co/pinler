// SPDX-License-Identifier: Apache-2.0
//! Copies of templates. A copy is a draft: no version, no yes and no figure comes along.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ConnectionTrait as _;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, Query};

use super::Moment;
use crate::tables::text::{self, Column};

/// Copies the drafts of one template to another one, each in its language. The words never leave the database, so a
/// hundred long templates cost no memory here.
pub(crate) async fn copy_drafts(
    txn: &TenantTxn,
    from: Uuid,
    to: Uuid,
    moment: &Moment,
) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let mut drafts = Query::select();
    drafts
        .column(Column::WorkspaceId)
        .expr(Expr::val(to))
        .columns([
            Column::Language,
            Column::Subject,
            Column::Preview,
            Column::Blocks,
            Column::Size,
        ])
        .expr(Expr::val(1))
        .expr(Expr::val(moment.by.clone()))
        .expr(Expr::val(moment.at))
        .from(text::Entity)
        .and_where(Column::WorkspaceId.eq(workspace))
        .and_where(Column::ItemId.eq(from));
    let mut copied = Query::insert();
    copied.into_table(text::Entity).columns([
        Column::WorkspaceId,
        Column::ItemId,
        Column::Language,
        Column::Subject,
        Column::Preview,
        Column::Blocks,
        Column::Size,
        Column::Revision,
        Column::ChangedBy,
        Column::ChangedAt,
    ]);
    copied
        .select_from(drafts)
        .map_err(|error| DbErr::Custom(error.to_string()))?;
    txn.conn().execute(&copied).await?;
    Ok(())
}
