// SPDX-License-Identifier: Apache-2.0
//! The errors a model provider gives.

use ever_pinler_core::contract::{CallError, Failure};

/// Why a model gave no answer. Every provider says one of these, and nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModelError {
    /// The service could not be reached, took too long, or failed on its side. Try again later.
    Unavailable,
    /// The service refused this request: a model it does not know, a request it cannot take, an answer it declines to
    /// write. The same request fails again.
    Refused,
    /// The service answered something that is no answer. Try again later.
    InvalidAnswer,
    /// The account is over a limit of the service. Try again after the wait it says.
    LimitReached,
    /// The settings or the key are missing or refused. Nothing works until a person changes them.
    NotConfigured,
}

impl ModelError {
    /// Every one of them.
    pub const ALL: [Self; 5] = [
        Self::Unavailable,
        Self::Refused,
        Self::InvalidAnswer,
        Self::LimitReached,
        Self::NotConfigured,
    ];

    /// Its code in an error.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Unavailable => "unavailable",
            Self::Refused => "refused",
            Self::InvalidAnswer => "invalid_answer",
            Self::LimitReached => "limit_reached",
            Self::NotConfigured => "not_configured",
        }
    }

    /// What a caller does with it.
    #[must_use]
    pub const fn failure(self) -> Failure {
        match self {
            Self::Unavailable | Self::InvalidAnswer | Self::LimitReached => Failure::Retry,
            Self::Refused => Failure::Permanent,
            Self::NotConfigured => Failure::Halt,
        }
    }

    /// The error, with what the log keeps. A limit says its wait with [`CallError::wait`].
    #[must_use]
    pub fn error(self, log: impl Into<String>) -> CallError {
        let code = self.code();
        match self.failure() {
            Failure::Retry => CallError::retry(code, log),
            Failure::Permanent => CallError::permanent(code, log),
            Failure::Halt => CallError::halt(code, log),
        }
    }

    /// The kind of an error, when it is one a provider gives.
    #[must_use]
    pub fn of(error: &CallError) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|one| one.code() == error.code && one.failure() == error.kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_reads_back_from_its_error() {
        for kind in ModelError::ALL {
            let error = kind.error("made up");
            assert_eq!(ModelError::of(&error), Some(kind));
            assert_eq!(error.kind, kind.failure());
        }
        let other = CallError::retry("refused", "the same code with another kind");
        assert_eq!(ModelError::of(&other), None);
    }

    #[test]
    fn a_missing_key_stops_the_work_and_a_limit_waits() {
        assert_eq!(ModelError::NotConfigured.failure(), Failure::Halt);
        let limit = ModelError::LimitReached.error("429").wait(60);
        assert_eq!((limit.kind, limit.wait_seconds), (Failure::Retry, Some(60)));
    }
}
