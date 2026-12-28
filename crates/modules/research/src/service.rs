// SPDX-License-Identifier: Apache-2.0
//! What the services of this module share: how a call ends, and the project and transaction it works in.

use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_db::{DbErr, TenantTxn, unanswered};
use ever_pinler_http::ApiError;
use ever_pinler_module_api::{ModuleContext, Unavailable};
use ever_pinler_projects_api::{Hold, HoldProject, Project, ProjectId, Projects};

/// The status of a failure nobody but the operator can do something about.
const INTERNAL: u16 = 500;

/// Why a call ends without its answer: a refusal a person reads, or a failure for the log.
#[derive(Debug)]
pub(crate) enum Stop {
    Refused(Problem),
    Failed(CallError),
}

impl From<Problem> for Stop {
    fn from(problem: Problem) -> Self {
        Self::Refused(problem)
    }
}

impl From<CallError> for Stop {
    fn from(error: CallError) -> Self {
        Self::Failed(error)
    }
}

impl From<DbErr> for Stop {
    fn from(error: DbErr) -> Self {
        Self::Failed(unanswered(error))
    }
}

impl From<Unavailable> for Stop {
    fn from(why: Unavailable) -> Self {
        Self::Failed(CallError::retry("unavailable", why.to_string()))
    }
}

/// What an operation refuses, a service refuses in the same words. What only the operator can mend stays in the log.
impl From<ApiError> for Stop {
    fn from(error: ApiError) -> Self {
        if error.problem.status != INTERNAL {
            return Self::Refused(*error.problem);
        }
        let log = error.log.unwrap_or(error.problem.message);
        Self::Failed(CallError::retry("internal", log))
    }
}

pub(crate) type Done<T> = Result<T, Stop>;

/// What a contract answers for a call.
pub(crate) fn answered<T>(done: Done<T>) -> Answer<Result<T, Problem>> {
    match done {
        Ok(found) => Ok(Ok(found)),
        Err(Stop::Refused(problem)) => Ok(Err(problem)),
        Err(Stop::Failed(error)) => Err(error),
    }
}

/// A project of the workspace of the call, with a transaction in that workspace.
pub(crate) struct Opened {
    pub(crate) project: Project,
    pub(crate) txn: TenantTxn,
}

impl Opened {
    pub(crate) async fn close(self) -> Done<()> {
        Ok(self.txn.commit().await?)
    }
}

pub(crate) async fn open(cx: &ModuleContext, call: &Call, project: ProjectId) -> Done<Opened> {
    let scope = call.scope()?;
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let project = projects.find(call, project).await??;
    let txn = cx.txn(&scope).await?;
    Ok(Opened { project, txn })
}

/// The project in the transaction a caller brought, held until that ends, so nothing waits for a second connection
/// while the first one is kept.
pub(crate) async fn hold<'a>(
    cx: &ModuleContext,
    call: &Call,
    transaction: &'a dyn Transaction,
    held: HoldProject,
) -> Done<(Project, &'a TenantTxn)> {
    let scope: TenantScope = call.scope()?;
    let txn = TenantTxn::of_caller(transaction)?;
    if txn.scope() != &scope {
        let log = "the transaction is for another workspace than the call";
        return Err(CallError::permanent("other_workspace", log).into());
    }
    let projects = cx.service::<dyn Projects>(&scope).await?;
    let project = projects.hold(call, transaction, held).await??;
    Ok((project, txn))
}

/// A project that stays as it is.
pub(crate) const fn shared(id: ProjectId) -> HoldProject {
    let hold = Hold::Shared;
    HoldProject { id, hold }
}

/// A project of which two callers at once take turns.
pub(crate) const fn alone(id: ProjectId) -> HoldProject {
    let hold = Hold::Alone;
    HoldProject { id, hold }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_reaches_the_person_and_a_failure_the_log() {
        let refused = ApiError::from(Problem::unavailable("provider_disabled", "It is off."));
        let answer = answered::<()>(Err(refused.into()));
        let problem = answer.expect("an answer").expect_err("a refusal");
        assert_eq!(
            (problem.status, problem.message.as_str()),
            (503, "It is off.")
        );
        let failed = ApiError::from(DbErr::Custom("connection reset".to_owned()));
        let error = answered::<()>(Err(failed.into())).expect_err("a failure");
        assert!(error.log.contains("connection reset"), "{}", error.log);
        assert_eq!(error.person, None);
    }
}
