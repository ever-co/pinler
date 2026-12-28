// SPDX-License-Identifier: Apache-2.0
//! What happens to the data of this module when a workspace is exported, erased or moved. Every table with something about
//! its people goes out page by page. What only keeps the module running stays here: the digests of keys and links, and the
//! names of the requests that were taken.

mod about_one;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, Txn, erase_rows, move_rows, page_by};
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};
use sea_orm::sea_query::{Expr, ExprTrait as _};
use sea_orm::{
    ColumnTrait as _, EntityTrait as _, QueryFilter as _, QuerySelect as _, QueryTrait as _,
};

use crate::tables::{
    AUDIENCE_ROUTES, CONFIRM_ROUTES, CONSENT_DETAILS, KEY_AUDIENCES, KEY_ROUTES, REQUESTS,
    declared, request,
};

pub(crate) struct SubscribersPlan;

/// The tables an export leaves out.
const KEPT_BACK: [&TableName; 4] = [&AUDIENCE_ROUTES, &CONFIRM_ROUTES, &KEY_ROUTES, &REQUESTS];

/// The columns that put the rows of a workspace into one order: the rest of the key.
fn order_of(table: &TableName) -> &'static [&'static str] {
    if *table == CONSENT_DETAILS {
        return &["event_id"];
    }
    if *table == KEY_AUDIENCES {
        return &["key_id", "audience_id"];
    }
    &["id"]
}

#[async_trait]
impl DataPlan for SubscribersPlan {
    fn tables(&self) -> Vec<TableName> {
        declared().into_iter().map(|table| table.name).collect()
    }

    fn personal(&self) -> Personal {
        Personal::Held(Arc::new(Self))
    }

    async fn export(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        for table in self.tables() {
            if KEPT_BACK.contains(&&table) {
                continue;
            }
            for page in 0.. {
                let rows = page_by(txn, &table, workspace, order_of(&table), page).await?;
                if rows.is_empty() {
                    break;
                }
                for row in rows {
                    sink.row(&table, row).await?;
                }
            }
        }
        Ok(())
    }

    async fn erase(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
    ) -> Result<(), PlanError> {
        for table in self.tables() {
            erase_rows(txn, &table, workspace).await?;
        }
        Ok(())
    }

    /// The keys move too: a site that signs people up for an audience goes on when the audience has a new workspace.
    async fn relocate(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<(), PlanError> {
        leave_known_requests(txn, from, to).await?;
        for table in self.tables() {
            move_rows(txn, &table, from, to).await?;
        }
        Ok(())
    }
}

/// A name that both workspaces took stands for the request of the one that stays.
async fn leave_known_requests(txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), DbErr> {
    let known = request::Entity::find()
        .select_only()
        .column(request::Column::CallerId)
        .column(request::Column::Name)
        .filter(request::Column::WorkspaceId.eq(to.uuid()))
        .into_query();
    let name = [
        Expr::col(request::Column::CallerId),
        Expr::col(request::Column::Name),
    ];
    request::Entity::delete_many()
        .filter(request::Column::WorkspaceId.eq(from.uuid()))
        .filter(Expr::tuple(name).in_subquery(known))
        .exec(txn.conn())
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests;
