// SPDX-License-Identifier: Apache-2.0
//! The history for other modules, `audits.history@1`.

use ever_pinler_audits_api::{AuditHistory, AuditsAsked, CompletedAudit};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_db::DbErr;
use ever_pinler_module_api::ModuleContext;

use crate::history;

pub(crate) struct HistoryService(pub(crate) ModuleContext);

#[async_trait]
impl AuditHistory for HistoryService {
    async fn completed(&self, call: &Call, asked: AuditsAsked) -> Answer<Vec<CompletedAudit>> {
        asked.check()?;
        let scope = call.scope()?;
        let read = async {
            let txn = self.0.txn(&scope).await?;
            let found = history::completed(&txn, asked.project.0, asked.audits).await?;
            txn.rollback().await?;
            Ok(found)
        };
        read.await.map_err(|error| unread(&error))
    }
}

fn unread(error: &DbErr) -> CallError {
    CallError::retry("database", error.to_string())
}
