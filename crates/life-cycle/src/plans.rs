// SPDX-License-Identifier: Apache-2.0
//! Whose plan covers which table.

use std::collections::BTreeSet;
use std::sync::Arc;

use ever_pinler_core::name::ModuleId;
use ever_pinler_db::{HostPlan, MigrationSet};
use ever_pinler_module_api::{DataPlan, ModuleContext, PlanError};

/// A module with its plan and what the plan works with.
pub(crate) struct PlannedModule<'a> {
    pub(crate) id: &'a ModuleId,
    pub(crate) context: &'a ModuleContext,
    pub(crate) plan: Arc<dyn DataPlan>,
}

impl PlannedModule<'_> {
    /// Why its plan stopped, with its name.
    pub(crate) fn failed(&self, error: &PlanError) -> PlanError {
        PlanError(format!("{}: {error}", self.id))
    }
}

/// The tables of the host that hold data of workspaces and are in no plan.
pub(crate) fn uncovered(sets: &[MigrationSet], plans: &[Arc<dyn HostPlan>]) -> Vec<String> {
    let covered: BTreeSet<_> = plans.iter().flat_map(|plan| plan.tables()).collect();
    let of_host = sets.iter().filter(|set| set.is_of_host());
    let tables = of_host.flat_map(MigrationSet::tables);
    let left = tables.filter(|table| table.holds_workspaces() && !covered.contains(&table.name));
    let problem = |name| format!("table {name} holds data of workspaces and no plan covers it");
    left.map(|table| problem(&table.name)).collect()
}
