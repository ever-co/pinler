// SPDX-License-Identifier: Apache-2.0
//! The turns of a schedule. Each schedule has one waiting job, due at its next time. A turn stores a queued run with
//! the request key of the old worker, queues its collection, moves the next time on by whole intervals past now and
//! queues the next turn, all in one transaction. Where somebody chose an hour, the next turn is at that hour on the clock
//! the project has now. A paused schedule ends its chain; resuming it starts the chain again.
//!
//! The key of a turn is its moment, so a chain started twice for the same time stays one, and the request key of the
//! run keeps a turn that runs twice from storing two runs.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Call;
use ever_pinler_core::name::JobKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, NewJob};
use ever_pinler_local_time::Zone;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{ProjectId, Projects};
use time::{Duration, OffsetDateTime};

use crate::clock::ChosenTime;
use crate::collect::COLLECT;
use crate::runs::{self, NewRun};
use crate::schedules;
use crate::series::series_of;
use crate::supplier::Supplier;
use crate::tables::schedule;

/// The kind of the job of a schedule's turn.
pub(crate) const DUE: JobKind = JobKind::from_static("schedule-due");

/// A turn only stores a run and queues it, so it needs little time.
const LONGEST: std::time::Duration = std::time::Duration::from_secs(120);
/// A turn this close to its time takes it, so a clock a little ahead of the queue's never sends it back.
const SLACK: Duration = Duration::minutes(1);

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(DUE, Due).limit(LONGEST)
}

/// The turn of a schedule at its next time, or now when that time has passed.
pub(crate) fn turn(row: &schedule::Model, now: OffsetDateTime) -> NewJob {
    let at = row.next_run_at.max(now);
    let key = format!("{}:{}", row.id, row.next_run_at.unix_timestamp());
    NewJob::about(DUE, row.id).key(key).at(at)
}

/// The request key of the run of a turn, as the old worker wrote it.
fn request_key(row: &schedule::Model) -> Result<String, JobError> {
    let at = ever_pinler_core::moment::text(row.next_run_at);
    let at = at.map_err(|error| JobError::Permanent(error.to_string()))?;
    Ok(format!("schedule:{}:{at}", row.id))
}

/// Stores the run of one turn.
struct Due;

#[async_trait]
impl JobHandler<ModuleContext> for Due {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let txn = cx.txn(&scope).await?;
        let found = schedules::find_any(&txn, id).await?;
        txn.rollback().await?;
        let Some(row) = found.filter(|row| row.enabled) else {
            return Ok(());
        };
        let call = call_in(cx, &scope).await?;
        let Some(series) = series(cx, &call, &scope, &row).await? else {
            return Ok(());
        };
        let zone = zone_of(cx, &call, &scope, &row).await?;
        let txn = cx.txn(&scope).await?;
        let Some(row) = schedules::find_any(&txn, id)
            .await?
            .filter(|row| row.enabled)
        else {
            txn.rollback().await?;
            return Ok(());
        };
        let now = cx.now();
        if row.next_run_at > now + SLACK {
            // Another turn moved the schedule on and queued the next one; this chain joins it.
            cx.jobs().add(&txn, turn(&row, now)).await?;
            txn.commit().await?;
            return Ok(());
        }
        let next = next_time(&row, zone.as_ref(), now);
        store_run(cx, &txn, &scope, &row, series, now).await?;
        plan_next(cx, &txn, row, next, now).await?;
        txn.commit().await?;
        Ok(())
    }

    /// A turn that failed for good queues the next one all the same, so a schedule never stops on its own.
    async fn ended(&self, cx: &ModuleContext, job: &Job, _: &JobEnd) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let txn = cx.txn(&scope).await?;
        let found = schedules::find_any(&txn, id).await?;
        txn.rollback().await?;
        let Some(row) = found.filter(|row| row.enabled) else {
            return Ok(());
        };
        let call = call_in(cx, &scope).await?;
        let zone = zone_of(cx, &call, &scope, &row).await?;
        let txn = cx.txn(&scope).await?;
        let Some(row) = schedules::find_any(&txn, id)
            .await?
            .filter(|row| row.enabled)
        else {
            txn.rollback().await?;
            return Ok(());
        };
        let now = cx.now();
        let next = next_time(&row, zone.as_ref(), now);
        plan_next(cx, &txn, row, next, now).await?;
        txn.commit().await?;
        Ok(())
    }
}

/// The time of the turn after this one: at the hour somebody chose, or whole intervals on.
fn next_time(row: &schedule::Model, zone: Option<&Zone>, now: OffsetDateTime) -> OffsetDateTime {
    let chosen = ChosenTime::of(row).zip(zone);
    let at_its_hour = chosen
        .and_then(|(chosen, zone)| chosen.next(zone, row.next_run_at, row.interval_minutes, now));
    at_its_hour.unwrap_or_else(|| schedules::next_after(row.next_run_at, row.interval_minutes, now))
}

/// Moves a schedule on to this time and queues its turn.
async fn plan_next(
    cx: &ModuleContext,
    txn: &TenantTxn,
    row: schedule::Model,
    next: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<(), JobError> {
    let row = schedules::move_on(txn, row, next).await?;
    cx.jobs().add(txn, turn(&row, now)).await?;
    Ok(())
}

/// Stores the run of a due schedule with its collection.
async fn store_run(
    cx: &ModuleContext,
    txn: &TenantTxn,
    scope: &TenantScope,
    row: &schedule::Model,
    series: String,
    now: OffsetDateTime,
) -> Result<(), JobError> {
    let new = NewRun {
        id: cx.ids().next(),
        project: row.project_id,
        schedule: Some(row.id),
        request_key: Some(request_key(row)?),
        provider: row.provider_id.clone(),
        capability: row.capability.clone(),
        input: row.input.as_object().cloned().unwrap_or_default(),
        series,
        at: now,
    };
    let run_id = new.id;
    if runs::insert(txn, scope.workspace().0, new).await? {
        cx.jobs().add(txn, NewJob::about(COLLECT, run_id)).await?;
    }
    Ok(())
}

/// A call to the services of the other modules in the workspace of a turn.
async fn call_in(cx: &ModuleContext, scope: &TenantScope) -> Result<Call, JobError> {
    let workspace = cx.workspaces().get(scope.workspace()).await?;
    let workspace = workspace.ok_or_else(|| JobError::Permanent("no such workspace".to_owned()))?;
    Ok(cx.call(&workspace))
}

/// The clock the project of a schedule has now. Nothing is asked for a schedule nobody chose an hour for.
async fn zone_of(
    cx: &ModuleContext,
    call: &Call,
    scope: &TenantScope,
    row: &schedule::Model,
) -> Result<Option<Zone>, JobError> {
    if row.at_minute.is_none() {
        return Ok(None);
    }
    let projects = cx.service::<dyn Projects>(scope).await?;
    let zone = projects.time_zone(call, ProjectId(row.project_id)).await?;
    Ok(zone.ok().and_then(|zone| Zone::named(&zone.name)))
}

/// The series of the runs of a schedule, or nothing when its project is gone, which ends its chain.
async fn series(
    cx: &ModuleContext,
    call: &Call,
    scope: &TenantScope,
    row: &schedule::Model,
) -> Result<Option<String>, JobError> {
    let projects = cx.service::<dyn Projects>(scope).await?;
    let Ok(project) = projects.find(call, ProjectId(row.project_id)).await? else {
        return Ok(None);
    };
    let supplier = Supplier::named(cx, scope, &row.provider_id).await?;
    let samples = supplier.map_or_default(|supplier| supplier.sample_fields(&row.capability));
    let input = row.input.as_object().cloned().unwrap_or_default();
    let series = series_of(
        &project,
        &row.provider_id,
        &row.capability,
        &input,
        &samples,
    );
    Ok(Some(series))
}
