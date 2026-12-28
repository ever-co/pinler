// SPDX-License-Identifier: Apache-2.0
//! What happens to senders and their domains when a workspace is exported, erased or moved.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, Txn, erase_rows, move_rows, page_of};
use ever_pinler_module_api::{DataPlan, ExportSink, ModuleContext, Personal, PlanError};
use sea_orm::entity::prelude::*;

use crate::blocks::{PeopleOnTheList, marks};
use crate::tables::{
    BLOCKS, CLIENTS, DOMAINS, IMPORT_PIECES, SENDER_PAUSES, SENDERS, SETTINGS, block, clients,
    declared,
};

/// The tables that leave with a workspace, each with the column that says where a page ends and what stays here. The keys
/// and the marks stay: together they would say of any address whether it is on the list, and alone they are worth nothing.
const ORDERED: [(TableName, &str, &[&str]); 7] = [
    (DOMAINS, "id", &[]),
    (SENDERS, "id", &[]),
    (SENDER_PAUSES, "id", &[]),
    (SETTINGS, "project_id", &[]),
    (CLIENTS, "workspace_id", &[]),
    (BLOCKS, "id", &["mark"]),
    (IMPORT_PIECES, "id", &["lines"]),
];

pub(crate) struct DeliveryPlan;

#[async_trait]
impl DataPlan for DeliveryPlan {
    fn tables(&self) -> Vec<TableName> {
        declared().into_iter().map(|table| table.name).collect()
    }

    async fn export(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        for (table, order, stays) in ORDERED {
            for page in 0.. {
                let rows = page_of(txn, &table, workspace, order, page).await?;
                if rows.is_empty() {
                    break;
                }
                for mut row in rows {
                    if let Some(row) = row.as_object_mut() {
                        row.retain(|column, _| !stays.contains(&column.as_str()));
                    }
                    sink.row(&table, row).await?;
                }
            }
        }
        Ok(())
    }

    /// A sender goes after what pauses it and before the domain it writes from, and the marks of an entry go with it.
    async fn erase(
        &self,
        _: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
    ) -> Result<(), PlanError> {
        let senders = [SENDER_PAUSES, SENDERS, DOMAINS];
        for table in [IMPORT_PIECES, BLOCKS, CLIENTS, SETTINGS]
            .into_iter()
            .chain(senders)
        {
            erase_rows(txn, &table, workspace).await?;
        }
        Ok(marks::erase(txn, workspace).await?)
    }

    /// The domains first: a sender with one goes along with it, and what pauses a sender goes along with that. The list goes with the key its entries are found by.
    async fn relocate(
        &self,
        cx: &ModuleContext,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<(), PlanError> {
        let list = marks::relocate(cx, txn, from, to).await;
        list.map_err(PlanError::new)?;
        leave_what_it_said_about_clients(txn, from).await?;
        for table in [DOMAINS, SENDERS, SETTINGS, BLOCKS, IMPORT_PIECES] {
            move_rows(txn, &table, from, to).await?;
        }
        Ok(())
    }

    /// Whoever is on the list. A sender is somebody of the project itself, and never one of the people it writes to.
    fn personal(&self) -> Personal {
        Personal::Held(Arc::new(PeopleOnTheList))
    }
}

/// Whether projects are separate clients is for the owners of the workspace a project comes to. What held for all of a
/// workspace goes on to hold for all of the next one.
async fn leave_what_it_said_about_clients(txn: &Txn, from: WorkspaceId) -> Result<(), DbErr> {
    let said = clients::Entity::find_by_id(from.uuid());
    let said = said.one(txn.conn()).await?;
    if !said.is_some_and(|said| said.separate) {
        block::Entity::update_many()
            .col_expr(block::Column::OnlyHere, Expr::value(false))
            .filter(block::Column::WorkspaceId.eq(from.uuid()))
            .exec(txn.conn())
            .await?;
    }
    erase_rows(txn, &CLIENTS, from).await
}
