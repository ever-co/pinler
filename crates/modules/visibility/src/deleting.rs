// SPDX-License-Identifier: Apache-2.0
//! The deletion of what a project tracked: its prompts, its answers and every figure made from them. The request turns
//! its engines off and stops its imports at once; a job then removes the rows, batch after batch. The brand, its
//! competitors, the personas, the markets and the ledger of the model calls stay.

use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::{AuditType, JobKind};
use ever_pinler_core::principal::Principal;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_events::{AuditDecl, AuditEntry, Door};
use ever_pinler_jobs::{Job, JobDecl, JobError, JobHandler, NewJob};
use ever_pinler_module_api::ModuleContext;
use uuid::Uuid;

use crate::pausing::take_back_waiting;
use crate::store::deletions::{Begun, begin, deletion_row, finish, remove_some, running};
use crate::tables::work::deletion;

pub(crate) const DELETE: JobKind = JobKind::from_static("delete-tracking");
/// A turn removes up to twenty batches, each in its own transaction.
const LONGEST: Duration = Duration::from_secs(300);
const MOST_BATCHES: usize = 20;
const MORE_ROWS: &str = "the next rows of the deletion";

const DELETED: AuditType = AuditType::from_static("visibility.tracking.deleted");

/// The entry of the audit record about a deletion.
pub(crate) fn audited() -> AuditDecl {
    AuditDecl::new(DELETED, "Deleted everything a project tracked in answers")
}

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(DELETE, DeleteTracking)
        .limit(LONGEST)
        .also_on_a_demo()
}

/// Starts the deletion of a project inside the transaction of the request, or goes on with the one that runs. The audit
/// record gets who started it and how much there was, once.
pub(crate) async fn start(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: Uuid,
    caller: &Principal,
) -> Result<deletion::Model, DbErr> {
    let row = if let Some(row) = running(txn, project).await? {
        row
    } else {
        take_back_waiting(cx, txn, project).await?;
        match begin(txn, cx.ids(), project, cx.now()).await? {
            Begun::Now { row, imports } => {
                let entry = AuditEntry::by_caller(DELETED, caller, Door::Api)
                    .about(project)
                    .detail("prompts", row.prompts)
                    .detail("answers", row.answers)
                    .detail("imports", imports);
                cx.audit().write(txn, entry).await?;
                row
            }
            Begun::Before(row) => row,
        }
    };
    let job = NewJob::about(DELETE, row.id).key(row.id.to_string());
    cx.jobs().add(txn, job).await?;
    Ok(row)
}

/// One turn of one deletion.
pub(crate) struct DeleteTracking;

#[async_trait]
impl JobHandler<ModuleContext> for DeleteTracking {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        for _ in 0..MOST_BATCHES {
            let txn = cx.txn(&scope).await?;
            let row = deletion_row(&txn, id).await?;
            let Some(row) = row.filter(|row| row.ended_at.is_none()) else {
                return Ok(());
            };
            let more = remove_some(&txn, &row, cx.now()).await?;
            if !more {
                finish(&txn, &row, cx.now()).await?;
            }
            txn.commit().await?;
            if !more {
                return Ok(());
            }
        }
        Err(JobError::not_now(MORE_ROWS, Duration::ZERO))
    }
}
