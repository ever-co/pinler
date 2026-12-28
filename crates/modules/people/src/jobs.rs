// SPDX-License-Identifier: Apache-2.0
//! What happens to people later, without anybody waiting for it.

use ever_pinler_core::async_trait;
use ever_pinler_core::name::JobKind;
use ever_pinler_jobs::{Job, JobDecl, JobError, JobHandler};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;

use crate::people::{Halt, People};
use crate::same::compare::compare;

/// Whoever is there twice is found in the night after a change.
pub(crate) const COMPARE_PEOPLE: JobKind = JobKind::from_static("compare-people");
/// The values of a removed field go a week after it.
pub(crate) const FORGET_FIELDS: JobKind = JobKind::from_static("forget-fields");

pub(crate) fn declared() -> Vec<JobDecl<ModuleContext>> {
    vec![
        JobDecl::new(COMPARE_PEOPLE, ComparePeople).also_on_a_demo(),
        JobDecl::new(FORGET_FIELDS, ForgetFields).also_on_a_demo(),
    ]
}

impl From<Halt> for JobError {
    fn from(halt: Halt) -> Self {
        match halt {
            Halt::Database(error) => error.into(),
            Halt::Overtaken => Self::Retry {
                log: "somebody else changed the same at that moment".to_owned(),
                wait: None,
            },
            Halt::Refused(problem) => Self::Permanent(problem.code.into_owned()),
            Halt::NoKey(error) => Self::Permanent(error.to_string()),
        }
    }
}

struct ComparePeople;

#[async_trait]
impl JobHandler<ModuleContext> for ComparePeople {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let project = ProjectId::from(job.record()?);
        Ok(compare(cx, &job.scope()?, project).await?)
    }
}

struct ForgetFields;

#[async_trait]
impl JobHandler<ModuleContext> for ForgetFields {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let txn = cx.txn(&job.scope()?).await?;
        let people = People {
            cx,
            txn: &txn,
            project: ProjectId::from(job.record()?),
        };
        people.forget_removed_fields().await?;
        txn.commit().await?;
        Ok(())
    }
}
