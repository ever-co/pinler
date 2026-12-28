// SPDX-License-Identifier: Apache-2.0
//! How a mailbox says that it cannot answer.
//!
//! The kind of the error says what the reader does: it tries again later, it starts over or leaves the mail out, or it
//! stops until a person acts. The log holds where it stopped and a number. It never holds the words of the server, which
//! can repeat a password or an address.

use ever_pinler_core::contract::CallError;

/// The stable codes.
pub mod codes {
    /// No conversation with the server came about.
    pub const NOT_REACHED: &str = "not_reached";
    /// The host has as much open for this workspace as it may. It is no word about the server: the reading keeps its turn,
    /// and the account did not fail.
    pub const NO_PLACE: &str = "no_place";
    /// The server asked to try later.
    pub const SERVER_BUSY: &str = "server_busy";
    /// The account asked too often.
    pub const TOO_MANY_REQUESTS: &str = "too_many_requests";
    /// The place to go on from is gone. The reader starts again at the time it read last.
    pub const CURSOR_LOST: &str = "cursor_lost";
    /// The server refused the login.
    pub const LOGIN_REFUSED: &str = "login_refused";
    /// The person or their administrator took the access back.
    pub const ACCESS_WITHDRAWN: &str = "access_withdrawn";
    /// The folder is not there any more.
    pub const FOLDER_GONE: &str = "folder_gone";
}

/// Try again: the server could not be reached.
#[must_use]
pub fn not_reached(log: impl Into<String>) -> CallError {
    CallError::retry(codes::NOT_REACHED, log)
}

/// Try again in a minute: the host had no place for one more connection of this workspace.
#[must_use]
pub fn no_place(log: impl Into<String>) -> CallError {
    CallError::retry(codes::NO_PLACE, log).wait(60)
}

/// Try again: the server asked for time, and said how much when `seconds` holds it.
#[must_use]
pub fn server_busy(log: impl Into<String>, seconds: Option<u64>) -> CallError {
    waiting(CallError::retry(codes::SERVER_BUSY, log), seconds)
}

/// Try again: the account asked too often.
#[must_use]
pub fn too_many_requests(log: impl Into<String>, seconds: Option<u64>) -> CallError {
    waiting(CallError::retry(codes::TOO_MANY_REQUESTS, log), seconds)
}

/// Start again at the time that was read last.
#[must_use]
pub fn cursor_lost(log: impl Into<String>) -> CallError {
    CallError::permanent(codes::CURSOR_LOST, log)
}

/// Stop: the login is refused. `sentence` says to a person what to change.
#[must_use]
pub fn login_refused(log: impl Into<String>, sentence: &str) -> CallError {
    CallError::halt(codes::LOGIN_REFUSED, log).person(sentence)
}

/// Stop: the access was taken back.
#[must_use]
pub fn access_withdrawn(log: impl Into<String>, sentence: &str) -> CallError {
    CallError::halt(codes::ACCESS_WITHDRAWN, log).person(sentence)
}

/// Stop: the folder is gone.
#[must_use]
pub fn folder_gone(log: impl Into<String>, sentence: &str) -> CallError {
    CallError::halt(codes::FOLDER_GONE, log).person(sentence)
}

fn waiting(error: CallError, seconds: Option<u64>) -> CallError {
    match seconds {
        Some(seconds) => error.wait(seconds),
        None => error,
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;

    use super::*;

    #[test]
    fn every_code_says_what_the_reader_does() {
        let table = [
            (not_reached("a"), "not_reached", Failure::Retry, None),
            (no_place("a"), "no_place", Failure::Retry, Some(60)),
            (
                server_busy("a", Some(30)),
                "server_busy",
                Failure::Retry,
                Some(30),
            ),
            (
                too_many_requests("a", None),
                "too_many_requests",
                Failure::Retry,
                None,
            ),
            (cursor_lost("a"), "cursor_lost", Failure::Permanent, None),
            (
                login_refused("a", "b"),
                "login_refused",
                Failure::Halt,
                None,
            ),
            (
                access_withdrawn("a", "b"),
                "access_withdrawn",
                Failure::Halt,
                None,
            ),
            (folder_gone("a", "b"), "folder_gone", Failure::Halt, None),
        ];
        for (error, code, kind, wait) in table {
            assert_eq!(error.code, code);
            assert_eq!(error.kind, kind, "{code}");
            assert_eq!(error.wait_seconds, wait, "{code}");
            let is_for_a_person = kind == Failure::Halt;
            assert_eq!(error.person.is_some(), is_for_a_person, "{code}");
        }
    }
}
