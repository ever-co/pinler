// SPDX-License-Identifier: Apache-2.0
//! The scheduled check of the entries Pinler follows: every sent pull request and issue until it is merged, closed or
//! needs its author, every server published to the MCP registry while it is listed, and every listing page while it
//! shows the product.
//!
//! Each followed entry has a chain of jobs. A job checks the entry once it is due, then queues the next one for when
//! the entry is due again. The key of a job holds the moment it is due, so two changes that queue the same check queue
//! it once.

use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::JobKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, NewJob};
use ever_pinler_module_api::ModuleContext;
use sea_orm::ActiveValue::Set;
use sea_orm::{ColumnTrait as _, EntityTrait as _, QueryFilter as _};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::build::Readers;
use crate::catalogue::destinations;
use crate::checks::followed;
use crate::entries::receipt_of;
use crate::tables::entry;

const CHECK: JobKind = JobKind::from_static("check-submission");
/// How many hours pass between two checks of an entry, unless the operator sets another number.
pub(crate) const CHECK_HOURS: &str = "PINLER_SUBMISSION_CHECK_HOURS";
const DEFAULT_HOURS: f64 = 6.0;
/// What the log says when a check fails, as before.
const NOT_CHECKED: &str =
    "A sent submission could not be checked. It is tried again at the next interval.";
/// One check reads one page or one answer of an API, so a turn needs little time.
const LONGEST: Duration = Duration::from_secs(120);

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(CHECK, CheckEntry).limit(LONGEST)
}

/// How long the module waits between two checks of an entry. A setting that is not a positive number counts as unset.
pub(crate) fn interval(setting: Option<&str>) -> time::Duration {
    let hours = setting
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|hours| hours.is_finite() && *hours > 0.0)
        .unwrap_or(DEFAULT_HOURS);
    time::Duration::seconds_f64(hours * 3_600.0)
}

/// Whether Pinler follows the entry as it is now: a sent or waiting thread, or a sent or listed listing.
pub(crate) fn is_followed(row: &entry::Model) -> bool {
    let receipt = receipt_of(row);
    let Some(kind) = receipt.as_ref().map(|receipt| receipt.kind.as_str()) else {
        return false;
    };
    let known = matches!(kind, "pull-request" | "issue" | "listing");
    known && followed(receipt.as_ref()).contains(&row.state)
}

/// When the entry is due: never checked is due at once, otherwise one interval after its last check.
pub(crate) fn due(row: &entry::Model, every: time::Duration) -> Option<OffsetDateTime> {
    row.last_checked_at.map(|checked| checked + every)
}

/// The job that checks the entry when it is due. None: Pinler does not follow the entry.
pub(crate) fn next_check(row: &entry::Model, every: time::Duration) -> Option<NewJob> {
    if !is_followed(row) {
        return None;
    }
    let job = NewJob::about(CHECK, row.id);
    let Some(at) = due(row, every) else {
        return Some(job.key(format!("{}:new", row.id)));
    };
    let key = format!("{}:{}", row.id, at.unix_timestamp());
    Some(job.key(key).at(at))
}

/// Queues the next check of the entry inside the transaction that wrote it, if Pinler follows it.
pub(crate) async fn follow_later(
    cx: &ModuleContext,
    txn: &TenantTxn,
    row: &entry::Model,
) -> Result<(), DbErr> {
    let every = interval(cx.env().get(CHECK_HOURS));
    if let Some(job) = next_check(row, every) {
        cx.jobs().add(txn, job).await?;
    }
    Ok(())
}

/// Begins the checks of these entries again after the module was off. One that was due in the meantime is made at once.
pub(crate) async fn begin_again(
    cx: &ModuleContext,
    txn: &TenantTxn,
    rows: &[entry::Model],
) -> Result<(), DbErr> {
    for row in rows.iter().filter(|row| is_followed(row)) {
        cx.jobs().withdraw(txn, &CHECK, row.id).await?;
        follow_later(cx, txn, row).await?;
    }
    Ok(())
}

/// The check of one entry.
pub(crate) struct CheckEntry;

#[async_trait]
impl JobHandler<ModuleContext> for CheckEntry {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let Some(row) = read(cx, &scope, id).await? else {
            return Ok(());
        };
        let every = interval(cx.env().get(CHECK_HOURS));
        let waits = due(&row, every).is_some_and(|at| at > cx.now());
        if !is_followed(&row) || waits {
            return queue_next(cx, &scope, id).await;
        }
        // A workspace that is gone takes its entries with it.
        let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
            return Ok(());
        };
        let site = site_of(cx, &row.destination_id);
        let readers = Readers::new(cx, scope, cx.call(&workspace));
        if readers.follow(row, site.as_deref()).await.is_err() {
            tracing::warn!("{NOT_CHECKED}");
            stamp(cx, &scope, id).await?;
        }
        queue_next(cx, &scope, id).await
    }

    /// A check that gave up still queues the next one, so the chain of an entry does not break. One the host cancelled
    /// because the module stayed off does not: [`begin_again`] queues it when the module is on again.
    async fn ended(&self, cx: &ModuleContext, job: &Job, end: &JobEnd) -> Result<(), JobError> {
        if matches!(end, JobEnd::Cancelled) {
            return Ok(());
        }
        let (scope, id) = (job.scope()?, job.record()?);
        stamp(cx, &scope, id).await?;
        queue_next(cx, &scope, id).await
    }
}

/// The site of a destination, where its listing pages are. None while the catalog cannot be read.
pub(crate) fn site_of(cx: &ModuleContext, destination: &str) -> Option<String> {
    let catalogue = destinations(cx).ok()?;
    catalogue
        .get(destination)
        .map(|playbook| playbook.url.clone())
}

async fn read(
    cx: &ModuleContext,
    scope: &TenantScope,
    id: Uuid,
) -> Result<Option<entry::Model>, DbErr> {
    let txn = cx.txn(scope).await?;
    let row = entry::Entity::find_by_id(id).one(txn.conn()).await?;
    txn.rollback().await?;
    Ok(row)
}

/// Marks the entry as checked now, as the old claim did before it read anything, so a failing check waits a whole
/// interval before the next try.
async fn stamp(cx: &ModuleContext, scope: &TenantScope, id: Uuid) -> Result<(), DbErr> {
    let txn = cx.txn(scope).await?;
    let change = entry::ActiveModel {
        last_checked_at: Set(Some(cx.now())),
        ..Default::default()
    };
    let this_one = entry::Column::Id.eq(id);
    let update = entry::Entity::update_many().set(change).filter(this_one);
    update.exec(txn.conn()).await?;
    txn.commit().await
}

/// Queues the check after this one, read from the entry as it is now.
async fn queue_next(cx: &ModuleContext, scope: &TenantScope, id: Uuid) -> Result<(), JobError> {
    let txn = cx.txn(scope).await?;
    let row = entry::Entity::find_by_id(id).one(txn.conn()).await?;
    if let Some(row) = row {
        follow_later(cx, &txn, &row).await?;
    }
    txn.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use time::Duration;

    use super::interval;

    #[test]
    fn the_interval_is_six_hours_unless_a_positive_number_is_set() {
        assert_eq!(interval(None), Duration::hours(6));
        assert_eq!(interval(Some("12")), Duration::hours(12));
        assert_eq!(interval(Some(" 0.5 ")), Duration::minutes(30));
        for unusable in ["0", "-3", "soon", "inf", "NaN", ""] {
            assert_eq!(interval(Some(unusable)), Duration::hours(6), "{unusable}");
        }
    }
}
