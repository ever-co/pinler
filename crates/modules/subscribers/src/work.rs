// SPDX-License-Identifier: Apache-2.0
//! One piece of work of this module in one transaction, and why it may not be done.
//!
//! What can be refused is asked before the first row changes, because whoever called may keep the transaction after a
//! refusal. People are asked for before a membership is taken.

use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call, CallError, Contract};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_db::{DbErr, TenantTxn, unanswered};
use ever_pinler_events_api::Event;
use ever_pinler_module_api::{ModuleContext, Unavailable};
use time::OffsetDateTime;
use uuid::Uuid;

/// Why something was not done.
#[derive(Debug)]
pub(crate) enum Halt {
    /// It is refused, and nothing changed. The caller shows the reason.
    Refused(Problem),
    /// Another module, or the database, gave no answer.
    Unanswered(CallError),
}

impl From<Problem> for Halt {
    fn from(problem: Problem) -> Self {
        Self::Refused(problem)
    }
}

impl From<CallError> for Halt {
    fn from(error: CallError) -> Self {
        Self::Unanswered(error)
    }
}

impl From<DbErr> for Halt {
    fn from(error: DbErr) -> Self {
        Self::Unanswered(unanswered(error))
    }
}

impl From<Unavailable> for Halt {
    fn from(unavailable: Unavailable) -> Self {
        Self::Unanswered(CallError::retry("not_available", unavailable.to_string()))
    }
}

impl Halt {
    /// Somebody else did the same at the same moment. Another try reads what they wrote.
    pub(crate) fn overtaken() -> Self {
        let log = "somebody else changed this person at the same moment";
        Self::Unanswered(CallError::retry("overtaken", log))
    }

    /// What a service answers.
    pub(crate) fn answer<T>(result: Result<T, Self>) -> Answer<Result<T, Problem>> {
        match result {
            Ok(done) => Ok(Ok(done)),
            Err(Self::Refused(problem)) => Ok(Err(problem)),
            Err(Self::Unanswered(error)) => Err(error),
        }
    }
}

/// A moment as the database keeps it, so that an answer and the next one say the same.
pub(crate) fn kept(at: OffsetDateTime) -> OffsetDateTime {
    let whole = at.nanosecond() / 1_000 * 1_000;
    at.replace_nanosecond(whole).unwrap_or(at)
}

/// The transaction something is done in, and the call it is done for.
#[derive(Clone, Copy)]
pub(crate) struct Work<'a> {
    pub(crate) cx: &'a ModuleContext,
    pub(crate) txn: &'a TenantTxn,
    pub(crate) call: &'a Call,
}

/// A transaction of its own for a question.
pub(crate) async fn begin(cx: &ModuleContext, call: &Call) -> Answer<TenantTxn> {
    cx.txn(&call.scope()?).await.map_err(unanswered)
}

impl<'a> Work<'a> {
    pub(crate) const fn new(cx: &'a ModuleContext, txn: &'a TenantTxn, call: &'a Call) -> Self {
        Self { cx, txn, call }
    }

    /// Work in the transaction of a caller, which has to be for the workspace of the call.
    pub(crate) fn of_caller(
        cx: &'a ModuleContext,
        call: &'a Call,
        transaction: &'a dyn Transaction,
    ) -> Answer<Self> {
        let txn = TenantTxn::of_caller(transaction).map_err(unanswered)?;
        if txn.scope() != &call.scope()? {
            let log = "the transaction is for another workspace than the call";
            return Err(CallError::permanent("other_workspace", log));
        }
        Ok(Self { cx, txn, call })
    }

    pub(crate) fn workspace(&self) -> Uuid {
        self.txn.scope().workspace().uuid()
    }

    pub(crate) fn now(&self) -> OffsetDateTime {
        kept(self.cx.now())
    }

    /// The service of another module.
    pub(crate) async fn service<C: Contract + ?Sized>(&self) -> Result<Arc<C>, Halt> {
        Ok(self.cx.service::<C>(self.txn.scope()).await?)
    }

    pub(crate) async fn emit<E: Event>(&self, event: &E) -> Result<(), Halt> {
        self.cx.events().emit(self.txn, event).await?;
        Ok(())
    }
}
