// SPDX-License-Identifier: Apache-2.0
//! The life of a workspace's data.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_core::principal::Workspace;
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_vault::VaultError;
use serde_json::Value;

use crate::context::ModuleContext;
use crate::personal::Personal;

/// Why a plan stopped. The host undoes the transaction and tries again later.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct PlanError(pub String);

impl PlanError {
    /// For this reason.
    #[must_use]
    pub fn new(reason: impl std::fmt::Display) -> Self {
        Self(reason.to_string())
    }
}

impl From<DbErr> for PlanError {
    fn from(error: DbErr) -> Self {
        Self::new(error)
    }
}

impl From<VaultError> for PlanError {
    fn from(error: VaultError) -> Self {
        Self::new(error)
    }
}

impl From<serde_json::Error> for PlanError {
    fn from(error: serde_json::Error) -> Self {
        Self::new(error)
    }
}

/// Takes the rows of an export.
#[async_trait]
pub trait ExportSink: Send {
    /// Takes one row. Sealed values and digests are left out by whoever calls this.
    async fn row(&mut self, table: &TableName, row: Value) -> Result<(), PlanError>;
}

/// What happens to the data of a module when a workspace is exported, erased or moved, and what a demo workspace holds.
///
/// The host runs the plans of every module in the build, switched off or not. It gives a transaction of the role that
/// owns the tables, which sees every workspace: every query here filters by the workspace it was given. For a table without
/// sealed values, `page_of`, `erase_rows` and `move_rows` of `ever-pinler-db` are enough.
#[async_trait]
pub trait DataPlan: Send + Sync {
    /// The tables it covers: every table of the module that holds data of workspaces.
    fn tables(&self) -> Vec<TableName>;

    /// Writes every row of a workspace into the sink.
    async fn export(
        &self,
        cx: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError>;

    /// Erases every row of a workspace. What the module keeps outside of the database goes with a job queued in this
    /// transaction: that job belongs to the installation, and there is none when the erase is undone.
    async fn erase(
        &self,
        cx: &ModuleContext,
        txn: &Txn,
        workspace: WorkspaceId,
    ) -> Result<(), PlanError>;

    /// Gives every row of one workspace to another. A sealed value is sealed again for the new one.
    async fn relocate(
        &self,
        cx: &ModuleContext,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<(), PlanError>;

    /// What it holds about single people. A module that works with a contract about people has to say it, or it does not
    /// start.
    fn personal(&self) -> Personal {
        Personal::Unsaid
    }

    /// Fills an empty demo workspace.
    async fn demo(
        &self,
        cx: &ModuleContext,
        txn: &Txn,
        workspace: &Workspace,
    ) -> Result<(), PlanError> {
        let _ = (cx, txn, workspace);
        Ok(())
    }
}
