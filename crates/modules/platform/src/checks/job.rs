// SPDX-License-Identifier: Apache-2.0
//! Asks the service behind a plugin whether it takes what a workspace saved.

use std::borrow::Cow;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::{JobKind, PartId};
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, NewJob, RetrySchedule};
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_plugin_api::plugin::Verified;
use uuid::Uuid;

use super::{Finding, finish, waiting};

const CHECK_SETTINGS: JobKind = JobKind::from_static("check-settings");
/// Somebody waits in front of the page, so a service that does not answer is given up soon.
const PAUSES: [Duration; 2] = [Duration::from_secs(5), Duration::from_secs(20)];
const LONGEST: Duration = Duration::from_secs(30);
const NO_ANSWER: &str =
    "The service did not answer, so nothing was checked. Save again to check it once more.";

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(CHECK_SETTINGS, CheckSettings)
        .retry(RetrySchedule(Cow::Borrowed(&PAUSES)))
        .limit(LONGEST)
}

/// The job of one check.
pub(crate) fn for_check(check: Uuid) -> NewJob {
    NewJob::about(CHECK_SETTINGS, check).key(check.to_string())
}

struct CheckSettings;

#[async_trait]
impl JobHandler<ModuleContext> for CheckSettings {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, check) = (job.scope()?, job.record()?);
        let txn = cx.txn(&scope).await?;
        let part = waiting(&txn, check).await?;
        // The service may take its time, so no connection waits with us.
        txn.rollback().await?;
        let Some(part) = part.and_then(|part| PartId::parse(part).ok()) else {
            return Ok(());
        };
        let found = match cx.verify(&scope, &part).await {
            Ok(Verified::Works { note }) => Finding::Passed(note),
            Ok(Verified::Refused { sentence }) => Finding::Failed(sentence),
            Ok(Verified::NotSupported)
            | Err(
                Unavailable::NotConnected | Unavailable::NotInstalled | Unavailable::SwitchedOff,
            ) => Finding::Nothing,
            Err(Unavailable::Failed(why)) => return Err(JobError::retry(why)),
        };
        write_down(cx, job, found).await
    }

    async fn ended(&self, cx: &ModuleContext, job: &Job, _: &JobEnd) -> Result<(), JobError> {
        write_down(cx, job, Finding::Failed(NO_ANSWER.to_owned())).await
    }
}

async fn write_down(cx: &ModuleContext, job: &Job, found: Finding) -> Result<(), JobError> {
    let txn = cx.txn(&job.scope()?).await?;
    finish(&txn, job.record()?, found, cx.now()).await?;
    txn.commit().await?;
    Ok(())
}
