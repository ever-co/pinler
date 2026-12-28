// SPDX-License-Identifier: Apache-2.0
//! The host's list of workspaces.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_db::{DbErr, Txn};

/// What a module asks to be done with a workspace. The host does it after the transaction is kept, finishes it after a
/// crash, and runs the data plan of every module where data is erased, moved or filled for the demo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceOrder {
    /// Make sure it exists. The module chooses the id, so it can write it down in the same transaction.
    Ensure(Workspace),
    /// Erase it with everything in it.
    Erase(WorkspaceId),
    /// Move everything in one workspace into another, then retire the first.
    Move {
        /// From here.
        from: WorkspaceId,
        /// To here.
        to: WorkspaceId,
    },
    /// Empty a demo workspace and fill it again with what each module shows there, in one transaction. Any other
    /// workspace is refused. While one such order waits, a second one for the same workspace is not placed.
    FillDemo(WorkspaceId),
}

/// The list of workspaces.
#[async_trait]
pub trait Workspaces: Send + Sync {
    /// The workspace of this name.
    async fn named(&self, name: &WorkspaceName) -> Result<Option<Workspace>, DbErr>;

    /// The workspace with this id.
    async fn get(&self, id: WorkspaceId) -> Result<Option<Workspace>, DbErr>;

    /// Makes sure a workspace of this name exists. Two servers that ask at the same time get the same one.
    async fn ensure(&self, name: &WorkspaceName, kind: WorkspaceKind) -> Result<Workspace, DbErr>;

    /// Places an order inside the transaction of a module, so it is there exactly when the change is.
    async fn order(&self, txn: &Txn, order: WorkspaceOrder) -> Result<(), DbErr>;
}
