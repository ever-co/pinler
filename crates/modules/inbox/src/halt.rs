// SPDX-License-Identifier: Apache-2.0
//! Why something is not done.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::problem::Problem;
use ever_pinler_db::{DbErr, unanswered};

use crate::keys::NoKeys;

/// Why something is not done.
#[derive(Debug)]
pub(crate) enum Halt {
    /// It is refused, and nothing changed. The caller shows the reason.
    Refused(Problem),
    /// It did not work.
    Failed(CallError),
}

impl From<Problem> for Halt {
    fn from(problem: Problem) -> Self {
        Self::Refused(problem)
    }
}

impl From<CallError> for Halt {
    fn from(error: CallError) -> Self {
        Self::Failed(error)
    }
}

impl From<DbErr> for Halt {
    fn from(error: DbErr) -> Self {
        Self::Failed(unanswered(error))
    }
}

impl Halt {
    /// What a service answers.
    pub(crate) fn answer<T>(result: Result<T, Self>) -> Answer<Result<T, Problem>> {
        match result {
            Ok(done) => Ok(Ok(done)),
            Err(Self::Refused(problem)) => Ok(Err(problem)),
            Err(Self::Failed(error)) => Err(error),
        }
    }
}

/// What a service answers when it needs a key and has none. Only a database that comes back helps by itself.
pub(crate) fn no_keys(error: NoKeys) -> CallError {
    match error {
        NoKeys::Database(error) => unanswered(error),
        other => CallError::permanent("no_key", other.to_string()),
    }
}
