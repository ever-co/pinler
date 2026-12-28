// SPDX-License-Identifier: Apache-2.0
//! Carrying out what modules ordered.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::AuditType;
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_db::{DbErr, Txn, workspaces};
use ever_pinler_events::AuditEntry;
use ever_pinler_jobs::{HOST, IntervalTask, JobError, TaskHandler, job_runs_in};
use ever_pinler_module_api::PlanError;
use ever_pinler_plugin_host::{
    ORDERS_TASK, OpenOrder, OpenWork, finish_order, give_up_order, open_orders, postpone_order,
};

use crate::LifeCycle;

const ERASED: AuditType = AuditType::from_static("host.workspace.erased");
const MOVED: AuditType = AuditType::from_static("host.workspace.moved");
const FILLED: AuditType = AuditType::from_static("host.workspace.filled");

/// What the log says when an order failed.
const NOT_DONE: &str = "a workspace could not be erased or moved";
const NOT_RESET: &str = "The demo workspaces could not be reset. They will be checked again.";
/// What it says when a workspace of the demo was filled again.
const RESET: &str = "The demo workspaces were reset.";

/// How long a new order waits at most. A move does not: its order makes the task due at once.
const EVERY: Duration = Duration::from_secs(5);

/// The longest all open orders together may take. What is not done by then is undone and begun again.
const LIMIT: Duration = Duration::from_hours(2);

/// How long an order waits after it failed for the first time. Every further time it waits twice as long.
const FIRST_WAIT: Duration = Duration::from_secs(15);
const LONGEST_WAIT: Duration = Duration::from_hours(1);

/// The task of the host that carries out orders.
#[must_use]
pub fn orders_task(life: Arc<LifeCycle>) -> IntervalTask<()> {
    IntervalTask::new(ORDERS_TASK, EVERY, FinishOrders(life)).limit(LIMIT)
}

struct FinishOrders(Arc<LifeCycle>);

#[async_trait]
impl TaskHandler<()> for FinishOrders {
    async fn run(&self, (): &()) -> Result<(), JobError> {
        Ok(self.0.finish_orders().await?)
    }
}

impl LifeCycle {
    /// Carries out the orders that are due, the oldest first. One that fails is tried again later and later, and a later
    /// order about the same workspace waits for it.
    pub async fn finish_orders(&self) -> Result<(), DbErr> {
        let txn = self.parts.owner.txn().await?;
        let orders = open_orders(&txn).await?;
        txn.commit().await?;
        let mut unfinished: BTreeSet<WorkspaceId> = BTreeSet::new();
        for order in orders {
            let now = self.parts.clock.now();
            let is_due = order.next_at.is_none_or(|next_at| next_at <= now);
            let mut workspaces = order.work.workspaces();
            let has_to_wait = workspaces.any(|workspace| unfinished.contains(&workspace));
            let is_done = is_due && !has_to_wait && self.finish(&order).await?;
            if !is_done {
                unfinished.extend(order.work.workspaces());
            }
        }
        Ok(())
    }

    /// Whether the order is done now.
    async fn finish(&self, order: &OpenOrder) -> Result<bool, DbErr> {
        let Err(error) = self.carry_out(order).await else {
            return Ok(true);
        };
        let said = match order.work {
            OpenWork::FillDemo(_) => NOT_RESET,
            OpenWork::Erase(_) | OpenWork::Move { .. } => NOT_DONE,
        };
        tracing::error!(order = %order.id, %error, "{said}");
        let next_at = self.parts.clock.now() + wait_after(order.failed);
        let txn = self.parts.owner.txn().await?;
        postpone_order(&txn, order, &error.to_string(), next_at).await?;
        txn.commit().await?;
        Ok(false)
    }

    async fn carry_out(&self, order: &OpenOrder) -> Result<(), PlanError> {
        let txn = self.parts.owner.txn().await?;
        if !finish_order(&txn, order.id, self.parts.clock.now()).await? {
            return Ok(());
        }
        let done = match order.work {
            OpenWork::Erase(workspace) => self.erase(&txn, workspace).await?,
            OpenWork::Move { from, to } => self.relocate(&txn, from, to).await?,
            OpenWork::FillDemo(demo) => self.fill(&txn, demo).await?,
        };
        let is_reset = matches!(
            (order.work, &done),
            (OpenWork::FillDemo(_), Done::Written(_))
        );
        match done {
            Done::Nothing => {}
            Done::Written(entry) => {
                let entry = entry.detail("order", order.id.to_string());
                self.parts.audit.write(&txn, &HOST, entry).await?;
            }
            Done::Impossible(problem) => {
                tracing::warn!(order = %order.id, %problem, "a workspace order cannot be carried out");
                give_up_order(&txn, order, &problem).await?;
            }
        }
        txn.commit().await?;
        if is_reset {
            tracing::info!(order = %order.id, "{RESET}");
        }
        Ok(())
    }

    /// Nothing when the workspace is gone already.
    async fn erase(&self, txn: &Txn, workspace: WorkspaceId) -> Result<Done, PlanError> {
        if workspaces::by_id(txn, workspace).await?.is_none() {
            return Ok(Done::Nothing);
        }
        self.no_job_runs(txn, workspace).await?;
        self.empty(txn, workspace).await?;
        workspaces::remove(txn, workspace).await?;
        let entry = AuditEntry::by_platform(ERASED).about(workspace.uuid());
        Ok(Done::Written(entry))
    }

    /// Nothing when there is nothing to move: the workspace is gone, or it is the target. A target that is gone can
    /// never take it, so the order ends with that problem and a later order about the source does not wait for it.
    async fn relocate(
        &self,
        txn: &Txn,
        from: WorkspaceId,
        to: WorkspaceId,
    ) -> Result<Done, PlanError> {
        if from == to {
            return Ok(Done::Nothing);
        }
        if workspaces::by_id(txn, from).await?.is_none() {
            return Ok(Done::Nothing);
        }
        if workspaces::by_id(txn, to).await?.is_none() {
            let gone = format!("the workspace {to}, which was to get everything, is gone");
            return Ok(Done::Impossible(gone));
        }
        self.no_job_runs(txn, from).await?;
        self.give(txn, from, to).await?;
        workspaces::remove(txn, from).await?;
        let entry = AuditEntry::by_platform(MOVED).about(from.uuid());
        Ok(Done::Written(entry.detail("to", to.to_string())))
    }

    /// Nothing when the workspace is gone. One that is no demo can never be filled.
    async fn fill(&self, txn: &Txn, demo: WorkspaceId) -> Result<Done, PlanError> {
        let Some(workspace) = workspaces::by_id(txn, demo).await? else {
            return Ok(Done::Nothing);
        };
        if workspace.kind != WorkspaceKind::Demo {
            return Ok(Done::Impossible(format!("the workspace {demo} is no demo")));
        }
        self.no_job_runs(txn, demo).await?;
        self.refill(txn, &workspace).await?;
        let entry = AuditEntry::by_platform(FILLED).about(demo.uuid());
        Ok(Done::Written(entry))
    }
}

impl LifeCycle {
    /// A job that a server works on keeps the workspace it was claimed for, and would write into one that is gone. So
    /// the order waits for it, and is tried again later like one that failed.
    async fn no_job_runs(&self, txn: &Txn, workspace: WorkspaceId) -> Result<(), PlanError> {
        if job_runs_in(txn, workspace, self.parts.clock.now()).await? {
            let waits =
                format!("a job of the workspace {workspace} is running, the order waits for it");
            return Err(PlanError(waits));
        }
        Ok(())
    }
}

/// What carrying out an order came to.
enum Done {
    /// There was nothing to do.
    Nothing,
    /// It was done, and the record of the installation says so.
    Written(AuditEntry),
    /// It can never be done, for this reason.
    Impossible(String),
}

/// How long something waits that failed this often before.
pub(crate) fn wait_after(failed: u32) -> Duration {
    let wait = FIRST_WAIT.saturating_mul(2_u32.saturating_pow(failed));
    wait.min(LONGEST_WAIT)
}

#[cfg(test)]
mod tests {
    use ever_pinler_test_utils::is_old_sentence;

    use super::{NOT_RESET, RESET};

    #[test]
    fn a_reset_says_what_it_said_before() {
        assert!(is_old_sentence(RESET));
        assert!(is_old_sentence(NOT_RESET));
    }
}
