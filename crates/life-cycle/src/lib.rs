// SPDX-License-Identifier: Apache-2.0
//! The life of a workspace's data: it is exported, erased, moved into another workspace, or filled for the demo.
//!
//! Every module of the build says what that means for its tables, in its `DataPlan`, whether a workspace switched it
//! off or the operator left it out. Every part of the host says it for its own tables, in a [`HostPlan`]. This crate runs
//! all of them, in one transaction of the role that owns the tables: a workspace is gone with everything in it, or it is
//! there as before. A row somebody else adds meanwhile undoes the whole transaction, and the order is tried again.
//!
//! Modules ask for it by an order (`Workspaces::order`), which is kept with the transaction that made it necessary.
//! [`orders_task`] carries orders out, so what a crash interrupts is done after the next start.
//!
//! A single person is erased in another way, by [`erases_task`]: one module after the other, each in transactions of its
//! own that see this workspace alone.

mod erases;
mod orders;
mod plans;

use std::sync::Arc;

use ever_pinler_core::clock::Clock;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_db::{DbErr, HostPlan, MigrationSet, OwnerDb, TableOwners, Txn, workspaces};
use ever_pinler_events::{AuditLog, EventsPlan};
use ever_pinler_http::RequestKeysPlan;
use ever_pinler_jobs::JobsPlan;
use ever_pinler_module_api::{ExportSink, PlanError};
use ever_pinler_plugin_host::{ErasesPlan, Host, PartsPlan};
use ever_pinler_vault::Vault;

pub use erases::{EraseLimits, erases_task};
pub use orders::orders_task;

use plans::{PlannedModule, uncovered};

/// What the life cycle works with.
#[expect(
    missing_debug_implementations,
    reason = "its parts are services, not values"
)]
pub struct LifeParts {
    /// The connections of the role that owns the tables.
    pub owner: OwnerDb,
    /// The host with every module of the build.
    pub host: Arc<Host>,
    /// The migration sets of this build, also those of modules the operator left out.
    pub sets: Vec<MigrationSet>,
    /// The plans of the host's own tables.
    pub plans: Vec<Arc<dyn HostPlan>>,
    /// The table of audit entries.
    pub audit: Arc<dyn AuditLog>,
    /// The time.
    pub clock: Arc<dyn Clock>,
}

/// Runs the data plans of everything that keeps data of a workspace.
pub struct LifeCycle {
    parts: LifeParts,
    limits: EraseLimits,
}

/// What an export holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exported {
    /// The workspace.
    pub workspace: Workspace,
    /// Modules that kept data in this database and are not in this build, by what the names of their tables start with.
    /// Nobody here can say which of it belongs to the workspace, so it is not in the export.
    pub missing: Vec<String>,
}

/// The plans for the tables of the host itself.
#[must_use]
pub fn host_plans(vault: Arc<dyn Vault>) -> Vec<Arc<dyn HostPlan>> {
    vec![
        Arc::new(PartsPlan::new(vault)),
        Arc::new(JobsPlan),
        Arc::new(EventsPlan),
        Arc::new(RequestKeysPlan),
        Arc::new(ErasesPlan),
    ]
}

impl LifeCycle {
    /// With these parts. It refuses when a table of the host holds data of workspaces and no plan covers it: that data
    /// would stay behind. The tables of a module are compared with its plan before, when the registry is checked.
    pub fn new(parts: LifeParts) -> Result<Self, Vec<String>> {
        let problems = uncovered(&parts.sets, &parts.plans);
        if problems.is_empty() {
            let limits = EraseLimits::default();
            Ok(Self { parts, limits })
        } else {
            Err(problems)
        }
    }

    /// The same, with other limits for a module that erases a person.
    #[must_use]
    pub const fn with_limits(mut self, limits: EraseLimits) -> Self {
        self.limits = limits;
        self
    }

    /// The modules that kept data in this database and are not in this build, by what the names of their tables start
    /// with. While there is one, no workspace can be erased, moved or filled for the demo.
    pub async fn strangers(&self) -> Result<Vec<String>, DbErr> {
        let txn = self.parts.owner.txn().await?;
        let owners = TableOwners::read(&txn).await?;
        Ok(owners.apart_from(&self.parts.sets))
    }

    /// Writes everything a workspace has into a sink, as it is at this moment. `None`: there is no such workspace.
    pub async fn export(
        &self,
        workspace: WorkspaceId,
        sink: &mut dyn ExportSink,
    ) -> Result<Option<Exported>, PlanError> {
        let txn = self.parts.owner.snapshot().await?;
        let Some(workspace) = workspaces::by_id(&txn, workspace).await? else {
            return Ok(None);
        };
        let owners = TableOwners::read(&txn).await?;
        for plan in &self.parts.plans {
            for table in plan.tables() {
                export_table(plan.as_ref(), &txn, &table, workspace.id, sink).await?;
            }
        }
        for module in self.modules(&owners) {
            let exported = module
                .plan
                .export(module.context, &txn, workspace.id, sink)
                .await;
            exported.map_err(|error| module.failed(&error))?;
        }
        txn.commit().await?;
        Ok(Some(Exported {
            workspace,
            missing: owners.apart_from(&self.parts.sets),
        }))
    }

    /// Empties a demo workspace and fills it again with what each module shows there. Any other workspace is refused.
    ///
    /// One server does it at a time, so it belongs into a task or a job. A module asks for it with the order
    /// `WorkspaceOrder::FillDemo`, which the runner of orders carries out.
    pub async fn fill_demo(&self, workspace: WorkspaceId) -> Result<(), PlanError> {
        let txn = self.parts.owner.txn().await?;
        let workspace = workspaces::by_id(&txn, workspace).await?;
        let demo = workspace.filter(|workspace| workspace.kind == WorkspaceKind::Demo);
        let demo = demo.ok_or_else(|| PlanError::new("this is no demo workspace"))?;
        self.refill(&txn, &demo).await?;
        txn.commit().await?;
        Ok(())
    }

    /// Empties a demo workspace and fills it again, in the transaction it is given.
    async fn refill(&self, txn: &Txn, demo: &Workspace) -> Result<(), PlanError> {
        self.empty(txn, demo.id).await?;
        let running = self.parts.host.installation().modules();
        for module in running {
            let plan = module.module.data_plan();
            let Some((plan, context)) = plan.zip(self.parts.host.context(&module.id)) else {
                continue;
            };
            let filled = plan.demo(context, txn, demo).await;
            filled.map_err(|error| PlanError(format!("{}: {error}", module.id)))?;
        }
        Ok(())
    }

    /// Erases everything in a workspace: first what modules keep, each before the ones it requires, then what the host
    /// keeps about it.
    async fn empty(&self, txn: &Txn, workspace: WorkspaceId) -> Result<(), PlanError> {
        let owners = self.without_strangers(txn).await?;
        for module in self.modules(&owners).into_iter().rev() {
            let erased = module.plan.erase(module.context, txn, workspace).await;
            erased.map_err(|error| module.failed(&error))?;
        }
        for plan in &self.parts.plans {
            plan.erase(txn, workspace).await?;
        }
        Ok(())
    }

    /// Gives everything in a workspace to another: each module after the ones it requires, then the host.
    async fn give(&self, txn: &Txn, from: WorkspaceId, to: WorkspaceId) -> Result<(), PlanError> {
        let owners = self.without_strangers(txn).await?;
        for module in self.modules(&owners) {
            let given = module.plan.relocate(module.context, txn, from, to).await;
            given.map_err(|error| module.failed(&error))?;
        }
        for plan in &self.parts.plans {
            plan.relocate(txn, from, to).await?;
        }
        Ok(())
    }

    /// Who has tables here. It fails when one of them is not in this build, because what it keeps about a workspace would
    /// stay behind.
    async fn without_strangers(&self, txn: &Txn) -> Result<TableOwners, PlanError> {
        let owners = TableOwners::read(txn).await?;
        let strangers = owners.apart_from(&self.parts.sets);
        if strangers.is_empty() {
            return Ok(owners);
        }
        let names = strangers.join(", ");
        let reason = format!(
            "this database has tables of {names}, which is not in this build; start a build that has it"
        );
        Err(PlanError(reason))
    }

    /// The modules of the build that have tables here: first those that run, each after the ones it requires, then those
    /// the operator left out.
    fn modules(&self, owners: &TableOwners) -> Vec<PlannedModule<'_>> {
        let modules = self.parts.host.every_module();
        let planned = modules.filter_map(|(module, context)| {
            let set = module.module.migrations()?;
            let has_tables = owners.have(&set);
            let plan = module.module.data_plan().filter(|_| has_tables)?;
            Some(PlannedModule {
                id: &module.id,
                context,
                plan,
            })
        });
        planned.collect()
    }
}

impl std::fmt::Debug for LifeCycle {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "LifeCycle({:?})", self.parts.host)
    }
}

async fn export_table(
    plan: &dyn HostPlan,
    txn: &Txn,
    table: &TableName,
    workspace: WorkspaceId,
    sink: &mut dyn ExportSink,
) -> Result<(), PlanError> {
    for page in 0.. {
        let rows = plan.export(txn, table, workspace, page).await?;
        if rows.is_empty() {
            break;
        }
        for row in rows {
            sink.row(table, row).await?;
        }
    }
    Ok(())
}
