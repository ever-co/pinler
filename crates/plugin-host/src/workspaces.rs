// SPDX-License-Identifier: Apache-2.0
//! The list of workspaces, as modules work with it.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::id::{IdGenerator, WorkspaceId};
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_db::{Db, DbErr, Txn, workspaces};
use ever_pinler_jobs::{HOST, make_due};
use ever_pinler_module_api::{WorkspaceOrder, Workspaces};

use crate::tables::orders::{self, ORDERS_TASK, OpenWork};

const NOT_YOURS: &str = "A module can erase or move only the workspace it works for.";
const DEMO: &str = "The demo workspace is never erased or moved: reset the demo instead.";
const KEPT: &str = "The workspace of this computer is never erased or moved: remove the data folder of Pinler instead.";
const NO_DEMO: &str = "Only a demo workspace is filled with the demo.";

/// The list in the table of the host.
#[derive(Clone)]
pub struct WorkspaceList {
    db: Db,
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGenerator>,
    kept: Option<WorkspaceName>,
}

impl WorkspaceList {
    /// Over these connections.
    #[must_use]
    pub fn new(db: Db, clock: Arc<dyn Clock>, ids: Arc<dyn IdGenerator>) -> Self {
        Self {
            db,
            clock,
            ids,
            kept: None,
        }
    }

    /// Never erases or moves away the workspace of this name: the one of an installation on the computer of one
    /// person, which the server holds while it runs.
    #[must_use]
    pub fn keeping(self, name: WorkspaceName) -> Self {
        Self {
            kept: Some(name),
            ..self
        }
    }

    /// Whether an order to move everything of another workspace into this one is still open.
    pub async fn awaits_a_move(&self, workspace: WorkspaceId) -> Result<bool, DbErr> {
        let txn = self.db.plain_txn().await?;
        let waits = orders::move_waits(&txn, workspace).await?;
        txn.commit().await?;
        Ok(waits)
    }

    /// Places an order that takes everything out of `source`, after the checks that keep it from the wrong hands.
    async fn place(&self, txn: &Txn, source: WorkspaceId, work: OpenWork) -> Result<(), DbErr> {
        let is_another = txn.workspace().is_some_and(|own| own != source);
        if is_another {
            return Err(refused(NOT_YOURS));
        }
        let source = workspaces::by_id(txn, source).await?;
        let target = match work {
            OpenWork::Move { to, .. } => workspaces::by_id(txn, to).await?,
            OpenWork::Erase(_) | OpenWork::FillDemo(_) => None,
        };
        let is_demo = |workspace: &Workspace| workspace.kind == WorkspaceKind::Demo;
        if source.iter().chain(&target).any(is_demo) {
            return Err(refused(DEMO));
        }
        let is_kept = |workspace: &Workspace| self.kept.as_ref() == Some(&workspace.name);
        if source.iter().any(is_kept) {
            return Err(refused(KEPT));
        }
        orders::place(txn, self.ids.next(), work, self.clock.now()).await
    }

    /// Places an order that fills a demo workspace again, unless one waits for it already. Any module may ask, since a
    /// fill changes nothing but the demo.
    async fn refill(&self, txn: &Txn, demo: WorkspaceId) -> Result<(), DbErr> {
        let workspace = workspaces::by_id(txn, demo).await?;
        let is_demo = workspace.is_some_and(|workspace| workspace.kind == WorkspaceKind::Demo);
        if !is_demo {
            return Err(refused(NO_DEMO));
        }
        if orders::fill_waits(txn, demo).await? {
            return Ok(());
        }
        let work = OpenWork::FillDemo(demo);
        orders::place(txn, self.ids.next(), work, self.clock.now()).await
    }
}

fn refused(sentence: &str) -> DbErr {
    DbErr::Custom(sentence.to_owned())
}

impl std::fmt::Debug for WorkspaceList {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("WorkspaceList")
    }
}

#[async_trait]
impl Workspaces for WorkspaceList {
    async fn named(&self, name: &WorkspaceName) -> Result<Option<Workspace>, DbErr> {
        let txn = self.db.plain_txn().await?;
        let found = workspaces::by_name(&txn, name).await?;
        txn.commit().await?;
        Ok(found)
    }

    async fn get(&self, id: WorkspaceId) -> Result<Option<Workspace>, DbErr> {
        let txn = self.db.plain_txn().await?;
        let found = workspaces::by_id(&txn, id).await?;
        txn.commit().await?;
        Ok(found)
    }

    async fn ensure(&self, name: &WorkspaceName, kind: WorkspaceKind) -> Result<Workspace, DbErr> {
        let txn = self.db.plain_txn().await?;
        let wanted = Workspace {
            id: WorkspaceId::new(self.ids.as_ref()),
            name: name.clone(),
            kind,
        };
        let found = match workspaces::by_name(&txn, name).await? {
            Some(found) => found,
            None if workspaces::add(&txn, &wanted, self.clock.now()).await? => wanted,
            // Another server added it at the same moment.
            None => {
                let found = workspaces::by_name(&txn, name).await?;
                found.ok_or_else(|| DbErr::RecordNotFound(format!("workspace {name}")))?
            }
        };
        txn.commit().await?;
        Ok(found)
    }

    async fn order(&self, txn: &Txn, order: WorkspaceOrder) -> Result<(), DbErr> {
        match order {
            WorkspaceOrder::Ensure(workspace) => {
                ensure_this(txn, &workspace, self.clock.now()).await
            }
            WorkspaceOrder::Erase(workspace) => {
                self.place(txn, workspace, OpenWork::Erase(workspace)).await
            }
            WorkspaceOrder::Move { from, to } => {
                self.place(txn, from, OpenWork::Move { from, to }).await?;
                // A person who just signed in waits for their work.
                make_due(txn, &HOST, &ORDERS_TASK, self.clock.now()).await
            }
            WorkspaceOrder::FillDemo(demo) => self.refill(txn, demo).await,
        }
    }
}

/// The module wrote the id down already, so a workspace of this name with another id is an error.
async fn ensure_this(
    txn: &Txn,
    workspace: &Workspace,
    now: time::OffsetDateTime,
) -> Result<(), DbErr> {
    if workspaces::add(txn, workspace, now).await? {
        return Ok(());
    }
    let same = workspaces::by_id(txn, workspace.id).await?;
    if same.as_ref() == Some(workspace) {
        return Ok(());
    }
    let name = &workspace.name;
    Err(DbErr::Custom(format!(
        "there is another workspace with the name or the id of {name}"
    )))
}
