// SPDX-License-Identifier: Apache-2.0
//! What a module begins again when a workspace switches it on.
//!
//! A job that queues the next one of its kind when it ends keeps itself going. While the module is off such a job waits,
//! and after seven days the host cancels it, and with it all that would have followed. Nothing in the module changes
//! when it is on again, so without this nothing would queue the job a second time.

use ever_pinler_core::async_trait;
use ever_pinler_core::name::{ModuleId, TaskName};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_events::{ConsumerDecl, EventConsumer, EventEnvelope};
use ever_pinler_jobs::JobError;
use ever_pinler_platform_api::ModuleSwitched;

use crate::ModuleContext;

/// Queues the jobs of a module that keep themselves going, from the rows they are about.
#[async_trait]
pub trait Resume: Send + Sync + 'static {
    /// Queues them for one workspace, in one transaction. A module that was off for an hour still has its jobs, so a job
    /// is queued under the key it has already, or the one that waits is taken back first.
    async fn resume(&self, cx: &ModuleContext, txn: &TenantTxn) -> Result<(), JobError>;
}

/// The consumer that does so once this module is switched on.
pub fn resumed(module: ModuleId, resume: impl Resume) -> ConsumerDecl<ModuleContext> {
    let name = TaskName::from_static("begin-again");
    ConsumerDecl::of::<ModuleSwitched>(name, Resumed { module, resume })
}

struct Resumed<R> {
    module: ModuleId,
    resume: R,
}

#[async_trait]
impl<R: Resume> EventConsumer<ModuleContext, ModuleSwitched> for Resumed<R> {
    async fn consume(
        &self,
        cx: &ModuleContext,
        event: ModuleSwitched,
        envelope: &EventEnvelope,
    ) -> Result<(), JobError> {
        let Some(workspace) = envelope.workspace else {
            return Ok(());
        };
        if !event.on || event.module != self.module {
            return Ok(());
        }
        let txn = cx.txn(&TenantScope::for_workspace(workspace)).await?;
        self.resume.resume(cx, &txn).await?;
        txn.commit().await?;
        Ok(())
    }
}
