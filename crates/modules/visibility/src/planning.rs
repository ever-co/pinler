// SPDX-License-Identifier: Apache-2.0
//! The plan of the samples of a project: every few minutes a job plans the slots of the next 24 hours, asks a new
//! pair at once, takes back the slots no longer wanted, and queues the job that asks each slot at its time. Saving
//! the engines starts it; a project whose engines are all off ends it. Each turn also sweeps the slots of the project:
//! late slots, jobs that were lost, and slots whose worker stopped. A paused project has no plan: its turn takes back
//! what still waits and ends.
//!
//! Each project has one such job, keyed by the project, so two turns never run side by side. After a turn it waits
//! for the next one without using up an attempt.

use std::collections::BTreeSet;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::JobKind;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::{Job, JobDecl, JobError, JobHandler, NewJob};
use ever_pinler_module_api::ModuleContext;
use uuid::Uuid;

use crate::domain::caps::day_of;
use crate::domain::schedule::{next_turn, plan};
use crate::pausing::take_back_waiting;
use crate::sampling;
use crate::settings::PromptCap;
use crate::store::engines::engines_of;
use crate::store::pauses::paused_since;
use crate::store::slots;
use crate::summarising::count_again;

pub(crate) const PLAN: JobKind = JobKind::from_static("plan-samples");
/// A turn reads and writes a day of slots of one project.
const LONGEST: Duration = Duration::from_secs(120);
const NEXT_TURN: &str = "the next turn of planning";

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(PLAN, PlanSamples).limit(LONGEST)
}

/// Plans the samples of a project, inside the transaction that changed what it asks: at once when the project has no
/// plan yet, else at its next turn.
pub(crate) async fn plan_soon(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: Uuid,
) -> Result<(), DbErr> {
    let job = NewJob::about(PLAN, project).key(project.to_string());
    cx.jobs().add(txn, job).await?;
    Ok(())
}

/// One turn of planning of one project.
pub(crate) struct PlanSamples;

#[async_trait]
impl JobHandler<ModuleContext> for PlanSamples {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, project) = (job.scope()?, job.record()?);
        let cap: PromptCap = cx.settings(&scope).await?;
        let now = cx.now();
        let txn = cx.txn(&scope).await?;
        if paused_since(&txn, project).await?.is_some() {
            take_back_waiting(cx, &txn, project).await?;
            txn.commit().await?;
            return Ok(());
        }
        let engines = engines_of(&txn, project).await?;
        let pairs = slots::pairs(&txn, project, &engines, cap.prompts, now).await?;
        let ahead = slots::ahead(&txn, project, now).await?;
        let turn = plan(&pairs, &ahead, now);
        slots::take_back(&txn, &turn.drop).await?;
        for slot in &turn.drop {
            sampling::withdraw(cx, &txn, *slot).await?;
        }
        let slow: BTreeSet<Uuid> = engines
            .iter()
            .filter(|one| one.slow)
            .map(|one| one.id)
            .collect();
        let added = slots::add(&txn, cx.ids(), project, turn.add, &slow, now).await?;
        for (slot, wanted) in &added {
            sampling::queue(cx, &txn, *slot, wanted.due, now).await?;
        }
        sampling::sweep(cx, &txn, project, &engines, now).await?;
        let today = day_of(now);
        count_again(
            cx,
            &txn,
            project,
            today.previous_day().into_iter().chain([today]),
        )
        .await?;
        txn.commit().await?;
        if pairs.is_empty() {
            return Ok(());
        }
        let wait = (next_turn(now) - now).unsigned_abs();
        Err(JobError::not_now(NEXT_TURN, wait))
    }
}
