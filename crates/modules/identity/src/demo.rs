// SPDX-License-Identifier: Apache-2.0
//! The reset of the demo. Every 10 minutes one server looks at when each workspace of the demo was filled the last time,
//! and asks the host to fill every one that was never filled or not for the hours between resets. The host fills it,
//! and the demo plan of this module writes down when. A fill that failed is tried again by the host; an order for a
//! workspace that waits for one already is not placed twice.

use std::time::Duration as Every;

use ever_pinler_auth::settings::DEMO_ROLES;
use ever_pinler_core::async_trait;
use ever_pinler_core::name::TaskName;
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_db::DbErr;
use ever_pinler_jobs::{IntervalTask, JobError, TaskHandler};
use ever_pinler_module_api::{ModuleContext, WorkspaceOrder};
use sea_orm::EntityTrait as _;
use time::Duration;

use crate::settings::IdentitySettings;
use crate::tables::demo_state;

/// The task. The host gives each turn to one server, so two never look at the same time.
pub(crate) fn task() -> IntervalTask<ModuleContext> {
    let name = TaskName::from_static("reset-demo");
    IntervalTask::new(name, Every::from_mins(10), ResetDemo)
}

struct ResetDemo;

#[async_trait]
impl TaskHandler<ModuleContext> for ResetDemo {
    async fn run(&self, cx: &ModuleContext) -> Result<(), JobError> {
        Ok(order_fills(cx).await?)
    }
}

/// Asks for a fill of each workspace of the demo that is due. Nothing where the demo is off.
pub(crate) async fn order_fills(cx: &ModuleContext) -> Result<(), DbErr> {
    let settings = IdentitySettings::of(cx);
    let Some(demo) = settings.offer.demo.as_ref() else {
        return Ok(());
    };
    let due_from = cx.now() - Duration::hours(i64::from(demo.reset_hours));
    let txn = cx.db().plain_txn().await?;
    for role in &DEMO_ROLES {
        let workspace = cx.workspaces().named(&role.workspace).await?;
        let Some(workspace) = workspace.filter(|one| one.kind == WorkspaceKind::Demo) else {
            continue;
        };
        let state = demo_state::Entity::find_by_id(workspace.id.uuid());
        let state = state.one(txn.conn()).await?;
        let is_due = state.is_none_or(|state| state.filled_at <= due_from);
        if is_due {
            let fill = WorkspaceOrder::FillDemo(workspace.id);
            cx.workspaces().order(&txn, fill).await?;
        }
    }
    txn.commit().await
}

#[cfg(test)]
mod tests;
