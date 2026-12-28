// SPDX-License-Identifier: Apache-2.0
//! `audits.history@1` in memory.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;

use crate::{AuditHistory, AuditsAsked, CompletedAudit, ProjectId};

/// An ended audit of a project of a workspace.
#[derive(Debug, Clone)]
struct Kept {
    workspace: WorkspaceId,
    project: ProjectId,
    audit: CompletedAudit,
}

/// The ended audits a test added. A copy shares the same audits.
#[derive(Debug, Clone, Default)]
pub struct FakeAuditHistory(Arc<Mutex<Vec<Kept>>>);

impl FakeAuditHistory {
    /// No audit yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// An ended audit of a project of a workspace.
    pub fn add(&self, workspace: WorkspaceId, project: ProjectId, audit: CompletedAudit) {
        self.audits().push(Kept {
            workspace,
            project,
            audit,
        });
    }

    /// Every audit is gone, as after a person deleted them.
    pub fn clear(&self) {
        self.audits().clear();
    }

    fn audits(&self) -> MutexGuard<'_, Vec<Kept>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[async_trait]
impl AuditHistory for FakeAuditHistory {
    async fn completed(&self, call: &Call, asked: AuditsAsked) -> Answer<Vec<CompletedAudit>> {
        asked.check()?;
        let workspace = call.scope()?.workspace();
        let audits = self.audits();
        let found = audits
            .iter()
            .filter(|kept| kept.workspace == workspace && kept.project == asked.project)
            .filter(|kept| asked.audits.contains(&kept.audit.id));
        let mut found: Vec<_> = found.map(|kept| kept.audit.clone()).collect();
        found.sort_by_key(|audit| (audit.created_at, audit.id));
        Ok(found)
    }
}
