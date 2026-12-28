// SPDX-License-Identifier: Apache-2.0
//! The job that hands an alert to its channel outside of Pinler: at least once, three attempts, the pauses of 5 and 10
//! seconds, and 10 seconds for the channel to answer each time. A channel that says how long to wait is asked again
//! after that time, and for a day such a wait uses up no attempt.
//!
//! The alert moves from queued to delivering before the channel is asked, and to delivered only with its receipt. A
//! server that stops after the receipt and before the result leaves it delivering; the job runs again and the channel,
//! which keeps one receipt for each alert, takes it once. A paused rule, or a channel the workspace may no longer use,
//! suppresses it. A refusal, or the third failure, fails it, and the job ends with the reason, which the log then holds.
//! An alert its channel took for some recipients only is partly delivered, and the log names the others.

use std::borrow::Cow;
use std::time::Duration;

use ever_pinler_alert_sink_api::{AlertDelivery, AlertEvent, Receipt, VERSION};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{CallError, Failure};
use ever_pinler_core::name::{AlertKind, JobKind};
use ever_pinler_db::TenantTxn;
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, NewJob, RetrySchedule};
use ever_pinler_module_api::ModuleContext;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use crate::tables::{Delivery, entry};
use crate::{channels, rules};

const DELIVER: JobKind = JobKind::from_static("deliver");
/// The pauses before the second and the third attempt.
const PAUSES: [Duration; 2] = [Duration::from_secs(5), Duration::from_secs(10)];
/// How long a channel has to answer.
const ANSWER_WITHIN: time::Duration = time::Duration::seconds(10);
/// How long one attempt may run, the channel's answer and the two writes around it.
const LONGEST: Duration = Duration::from_secs(30);
/// The attempts of one alert.
pub(crate) const ATTEMPTS: i32 = 3;
/// How long after it was queued a channel may make an alert wait without using up its attempts.
const PATIENCE: time::Duration = time::Duration::DAY;

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(DELIVER, Deliver)
        .retry(RetrySchedule(Cow::Borrowed(&PAUSES)))
        .limit(LONGEST)
}

/// The job of one alert. A second one is not queued while the first one is there.
pub(crate) fn of_alert(alert: Uuid) -> NewJob {
    NewJob::about(DELIVER, alert).key(alert.to_string())
}

/// The job of an alert that failed or was suppressed at `ended`, queued once more. Two people who ask at once queue one.
pub(crate) fn again(alert: Uuid, ended: OffsetDateTime) -> NewJob {
    let key = format!("{alert}:{}", ended.unix_timestamp_nanos());
    NewJob::about(DELIVER, alert).key(key)
}

struct Deliver;

#[async_trait]
impl JobHandler<ModuleContext> for Deliver {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let txn = cx.txn(&scope).await?;
        let Some(found) = waiting(&txn, id).await? else {
            txn.rollback().await?;
            return Ok(());
        };
        let rule = rules::of_alert(&txn, &found).await?;
        // The channels are asked without a connection waiting on them.
        txn.rollback().await?;
        let sink = if rule.is_some_and(|rule| rule.enabled) {
            let workspace = found.workspace_id;
            let sink = channels::outside(cx, workspace, &found.channel).await;
            sink.map_err(JobError::retry)?
        } else {
            None
        };
        let Some(sink) = sink else {
            return write_down(cx, job, Delivery::Suppressed, None).await;
        };
        let delivery = event_of(&found).and_then(|event| {
            let written = AlertDelivery::of(&event);
            written.map_err(|error| format!("the alert cannot be written as its event: {error}"))
        });
        let delivery = delivery.map_err(JobError::Permanent)?;
        let attempt = i32::try_from(job.attempt).unwrap_or(ATTEMPTS).min(ATTEMPTS);
        write_down(cx, job, Delivery::Delivering, Some(attempt)).await?;
        let mut call = cx.installation_call();
        call.deadline = cx.now() + ANSWER_WITHIN;
        match sink.deliver(&call, delivery).await {
            Ok(receipt) => taken(cx, job, &found, &receipt).await,
            Err(error) => not_taken(cx, job, &found.channel, attempt, &error).await,
        }
    }

    async fn ended(&self, cx: &ModuleContext, job: &Job, end: &JobEnd) -> Result<(), JobError> {
        let state = match end {
            JobEnd::Cancelled => Delivery::Suppressed,
            JobEnd::Failed { .. } | JobEnd::PastLimit => Delivery::Failed,
        };
        write_down(cx, job, state, None).await
    }
}

/// The channel took the alert, for every recipient or for some.
async fn taken(
    cx: &ModuleContext,
    job: &Job,
    found: &entry::Model,
    receipt: &Receipt,
) -> Result<(), JobError> {
    if receipt.refused.is_empty() {
        return write_down(cx, job, Delivery::Delivered, None).await;
    }
    let (alert, channel) = (found.id, &found.channel);
    let refused = receipt.refused.join(", ");
    tracing::warn!(%alert, channel, refused, "an alert did not reach every recipient");
    write_down(cx, job, Delivery::PartlyDelivered, None).await
}

/// The channel did not take the alert. It fails for good, comes back after the usual pause, or comes back when the
/// channel said.
async fn not_taken(
    cx: &ModuleContext,
    job: &Job,
    channel: &str,
    attempt: i32,
    error: &CallError,
) -> Result<(), JobError> {
    let log = format!("{channel} did not take the alert: {}", error.log);
    let asked = error.wait_seconds.map(Duration::from_secs);
    let may_wait = error.kind == Failure::Retry && cx.now() < job.queued_at + PATIENCE;
    if let Some(wait) = asked.filter(|_| may_wait) {
        write_down(cx, job, Delivery::Queued, None).await?;
        return Err(JobError::not_now(log, wait));
    }
    if error.kind == Failure::Permanent || attempt >= ATTEMPTS {
        write_down(cx, job, Delivery::Failed, None).await?;
        return Err(JobError::Permanent(log));
    }
    write_down(cx, job, Delivery::Queued, None).await?;
    Err(JobError::Retry { log, wait: asked })
}

/// The alert, while it still waits for its channel.
async fn waiting(txn: &TenantTxn, id: Uuid) -> Result<Option<entry::Model>, DbErr> {
    let found = entry::Entity::find_by_id(id)
        .filter(entry::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .one(txn.conn())
        .await?;
    let waits =
        |found: &entry::Model| matches!(found.delivery, Delivery::Queued | Delivery::Delivering);
    Ok(found.filter(waits))
}

/// Writes the changed columns of an alert.
pub(crate) async fn change(txn: &TenantTxn, row: entry::ActiveModel) -> Result<(), DbErr> {
    entry::Entity::update(row)
        .validate()?
        .filter(entry::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

/// Moves the alert of the job on, when it still waits, with the number of its attempt when one starts.
async fn write_down(
    cx: &ModuleContext,
    job: &Job,
    state: Delivery,
    attempt: Option<i32>,
) -> Result<(), JobError> {
    let txn = cx.txn(&job.scope()?).await?;
    let Some(found) = waiting(&txn, job.record()?).await? else {
        txn.rollback().await?;
        return Ok(());
    };
    let now = cx.now();
    let mut row: entry::ActiveModel = found.into();
    row.delivery = Set(state);
    if let Some(attempt) = attempt {
        row.attempts = Set(attempt);
    }
    let delivered_at: Option<OffsetDateTime> = state.is_taken().then_some(now);
    row.delivered_at = Set(delivered_at);
    row.updated_at = Set(now);
    change(&txn, row).await?;
    txn.commit().await?;
    Ok(())
}

/// The event the channel receives: version 1, with the id of the alert.
fn event_of(found: &entry::Model) -> Result<AlertEvent, String> {
    let trigger = AlertKind::parse(found.kind.as_str());
    let trigger =
        trigger.map_err(|error| format!("the kind {} is no name: {error}", found.kind))?;
    Ok(AlertEvent {
        version: VERSION,
        id: found.id,
        project_id: found.project_id,
        trigger,
        run_id: found.run_id,
        baseline_run_id: found.earlier_run_id,
        observed_at: found.observed_at,
        previous_position: found.previous_position,
        current_position: found.current_position,
        details: found.details.clone().unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests;
