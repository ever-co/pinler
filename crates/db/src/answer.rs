// SPDX-License-Identifier: Apache-2.0
//! A failure of the database, as the caller of a service hears of it.

use ever_pinler_core::contract::CallError;

/// What a service answers when its database does not. Nothing was kept, so another try may work.
#[must_use]
pub fn unanswered(error: impl std::fmt::Display) -> CallError {
    CallError::retry("database", error.to_string())
}

/// What a service answers when the commit of an operation that is never sent again fails: the database may have kept
/// it, so nobody knows whether it was done, and another try could do it twice.
#[must_use]
pub fn unknown_if_kept(error: impl std::fmt::Display) -> CallError {
    CallError::outcome_unknown(error.to_string())
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Failure, Resend};

    use super::*;

    #[test]
    fn a_lost_commit_is_never_worth_another_try() {
        let settled = Resend::Never.settle::<()>(Err(unknown_if_kept("connection reset")));
        let error = settled.expect_err("a failure");
        assert_eq!(
            (error.kind, &*error.code),
            (Failure::Permanent, "outcome_unknown")
        );
        assert_eq!(error.log, "connection reset");
        let before = unanswered("connection refused");
        assert_eq!((before.kind, &*before.code), (Failure::Retry, "database"));
    }
}
