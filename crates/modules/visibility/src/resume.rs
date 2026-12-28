// SPDX-License-Identifier: Apache-2.0
//! What goes on by itself in a project begins again once a workspace switched the module on: the planning of its samples,
//! the reading of the answers that still wait, the daily look at its figures and at the answers it kept for long enough,
//! and the reading of the pages its answers cite.

use std::collections::BTreeSet;

use ever_pinler_core::async_trait;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::JobError;
use ever_pinler_module_api::{ModuleContext, Resume};
use sea_orm::{EntityTrait, QuerySelect as _};
use uuid::Uuid;

use crate::planning::plan_soon;
use crate::reading::read_soon;
use crate::reading_pages::read_pages;
use crate::retiring::watch;
use crate::tables::answers::answer;
use crate::tables::setup::engine;
use crate::tables::work::rebuild;
use crate::watching::watch_figures;

/// Each of these jobs has the key of its project, so one that still waits is not queued twice. A project that has nothing
/// to plan, to read or to remove ends its job at the first turn.
pub(crate) struct BeginAgain;

#[async_trait]
impl Resume for BeginAgain {
    async fn resume(&self, cx: &ModuleContext, txn: &TenantTxn) -> Result<(), JobError> {
        for project in projects_in::<engine::Entity>(txn, engine::Column::ProjectId).await? {
            plan_soon(cx, txn, project).await?;
        }
        for project in projects_in::<rebuild::Entity>(txn, rebuild::Column::ProjectId).await? {
            read_soon(cx, txn, project).await?;
        }
        for project in projects_in::<answer::Entity>(txn, answer::Column::ProjectId).await? {
            watch(cx, txn, project).await?;
            watch_figures(cx, txn, project).await?;
            read_pages(cx, txn).await?;
        }
        Ok(())
    }
}

/// The projects of the workspace that have rows of this kind.
async fn projects_in<E: EntityTrait>(
    txn: &TenantTxn,
    project: E::Column,
) -> Result<BTreeSet<Uuid>, DbErr> {
    let query = E::find().select_only().column(project).distinct();
    let found: Vec<Uuid> = query.into_tuple().all(txn.conn()).await?;
    Ok(found.into_iter().collect())
}
