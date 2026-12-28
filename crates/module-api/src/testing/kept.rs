// SPDX-License-Identifier: Apache-2.0
//! What a module left with the host.

use std::sync::Mutex;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::{JobId, SystemIds};
use ever_pinler_core::name::{JobKind, ModuleId};
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_events::{AuditEntry, AuditLog, EventEnvelope, Outbox};
use ever_pinler_jobs::{Job, JobQueue, NewJob};
use ever_pinler_test_utils::TEST_NOW;
use uuid::Uuid;

use super::locked;

/// The queue, the outbox and the audit record in memory. Nothing in it is undone with a transaction.
#[derive(Default)]
pub(super) struct Kept {
    jobs: Mutex<Vec<(Option<String>, Job)>>,
    events: Mutex<Vec<EventEnvelope>>,
    audit: Mutex<Vec<AuditEntry>>,
}

impl Kept {
    pub(super) fn jobs(&self) -> Vec<Job> {
        let jobs = locked(&self.jobs);
        jobs.iter().map(|(_, job)| job.clone()).collect()
    }

    pub(super) fn events(&self) -> Vec<EventEnvelope> {
        locked(&self.events).clone()
    }

    pub(super) fn audit(&self) -> Vec<AuditEntry> {
        locked(&self.audit).clone()
    }
}

#[async_trait]
impl JobQueue for Kept {
    async fn add(&self, txn: &Txn, _: &ModuleId, job: NewJob) -> Result<Option<JobId>, DbErr> {
        let mut jobs = locked(&self.jobs);
        let is_same = |(key, one): &(Option<String>, Job)| one.kind == job.kind && *key == job.key;
        if job.key.is_some() && jobs.iter().any(is_same) {
            return Ok(None);
        }
        let id = JobId::new(&SystemIds);
        let queued = Job {
            id,
            kind: job.kind,
            workspace: txn.workspace(),
            record: job.record,
            attempt: 1,
            queued_at: TEST_NOW,
        };
        jobs.push((job.key, queued));
        Ok(Some(id))
    }

    async fn withdraw(
        &self,
        _: &Txn,
        _: &ModuleId,
        kind: &JobKind,
        record: Uuid,
    ) -> Result<u64, DbErr> {
        let mut jobs = locked(&self.jobs);
        let before = jobs.len();
        jobs.retain(|(_, job)| job.kind != *kind || job.record != Some(record));
        Ok((before - jobs.len()) as u64)
    }
}

#[async_trait]
impl Outbox for Kept {
    async fn write(&self, _: &Txn, event: EventEnvelope) -> Result<(), DbErr> {
        locked(&self.events).push(event);
        Ok(())
    }
}

#[async_trait]
impl AuditLog for Kept {
    async fn write(&self, _: &Txn, _: &ModuleId, entry: AuditEntry) -> Result<(), DbErr> {
        locked(&self.audit).push(entry);
        Ok(())
    }
}
