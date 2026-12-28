// SPDX-License-Identifier: Apache-2.0
//! What happens to the events and the audit entries when their workspace is exported, erased or moved.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_db::{DbErr, HostPlan, Txn, move_rows, page_of};
use serde_json::Value;

use crate::leaving::{ENDS, forget_numbers};

const EVENTS: TableName = TableName::from_static("host_events");
const AUDIT: TableName = TableName::from_static("host_audit");

/// The plan for the tables of this crate.
#[derive(Debug, Clone, Copy, Default)]
pub struct EventsPlan;

#[async_trait]
impl HostPlan for EventsPlan {
    fn tables(&self) -> Vec<TableName> {
        vec![EVENTS, AUDIT, ENDS]
    }

    /// Events and entries hold ids and names of types, the oldest first. How far the list of events was read says nothing
    /// to anybody else.
    async fn export(
        &self,
        txn: &Txn,
        table: &TableName,
        workspace: WorkspaceId,
        page: u64,
    ) -> Result<Vec<Value>, DbErr> {
        if *table == ENDS {
            return Ok(Vec::new());
        }
        page_of(txn, table, workspace, "id", page).await
    }

    /// In the new workspace the events get new numbers, behind those that were read there.
    async fn relocate(&self, txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), DbErr> {
        forget_numbers(txn, from).await?;
        move_rows(txn, &EVENTS, from, to).await?;
        move_rows(txn, &AUDIT, from, to).await
    }
}
