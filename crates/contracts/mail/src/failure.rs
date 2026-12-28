// SPDX-License-Identifier: Apache-2.0
//! How a mail provider says that a message did not go out.
//!
//! The kind of the error says what the caller does: [`Failure::Retry`] for a server that is away or busy,
//! [`Failure::Permanent`] for a message the server refused, [`Failure::Halt`] for a sender that cannot work until the
//! operator changes something. A message that may have arrived is never sent again: its lost answer becomes
//! `outcome_unknown` (see [`ever_pinler_core::contract::Resend::settle`]).
//!
//! The log of a failure that a mail server caused holds only where the conversation stopped and the number the server
//! answered, `EAUTH 535`, in the words of the old mail library. Never the server's own words, which can repeat a
//! password or an address.

use ever_pinler_core::contract::{CallError, Failure};

/// The stable codes of mail failures.
pub mod codes {
    /// The message itself cannot be sent: no recipient, a subject of two lines, a header that would replace another.
    pub const BAD_MESSAGE: &str = "bad_message";
    /// No sender of this name exists.
    pub const UNKNOWN_SENDER: &str = "unknown_sender";
    /// The operator has not set this sender up.
    pub const SENDER_NOT_SET_UP: &str = "sender_not_set_up";
    /// The time the caller gave ran out before anything was sent.
    pub const DEADLINE_PASSED: &str = "deadline_passed";
    /// No conversation with the mail server came about. Nothing was sent.
    pub const NOT_REACHED: &str = "not_reached";
    /// The mail server asked to try later.
    pub const SERVER_BUSY: &str = "server_busy";
    /// The mail server refused the message or every recipient.
    pub const REFUSED: &str = "refused";
    /// The mail server refused the login.
    pub const LOGIN_REFUSED: &str = "login_refused";
    /// No secure connection could be made.
    pub const TLS_FAILED: &str = "tls_failed";
}

/// Where a conversation with a mail server stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Stage {
    /// The server could not be reached, or closed the connection.
    Connection,
    /// The name of the server could not be looked up.
    Dns,
    /// The server did not answer in time.
    Timeout,
    /// The secure connection failed.
    Tls,
    /// The server refused the login.
    Auth,
    /// The server refused the sender or the recipients.
    Envelope,
    /// The server refused the message.
    Message,
    /// The server answered something the protocol does not allow.
    Protocol,
}

impl Stage {
    const ALL: [Self; 8] = [
        Self::Connection,
        Self::Dns,
        Self::Timeout,
        Self::Tls,
        Self::Auth,
        Self::Envelope,
        Self::Message,
        Self::Protocol,
    ];

    /// The word of the old mail library.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Connection => "ECONNECTION",
            Self::Dns => "EDNS",
            Self::Timeout => "ETIMEDOUT",
            Self::Tls => "ETLS",
            Self::Auth => "EAUTH",
            Self::Envelope => "EENVELOPE",
            Self::Message => "EMESSAGE",
            Self::Protocol => "EPROTOCOL",
        }
    }
}

/// A failure that a mail server caused: where it stopped, and the number it answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MailFailure {
    /// Where the conversation stopped.
    pub stage: Stage,
    /// The number the server answered, when it answered one.
    pub reply: Option<u16>,
}

impl MailFailure {
    /// A failure at this stage.
    #[must_use]
    pub const fn at(stage: Stage, reply: Option<u16>) -> Self {
        Self { stage, reply }
    }

    /// `EAUTH 535`, or `ECONNECTION` without a number.
    #[must_use]
    pub fn details(self) -> String {
        match self.reply {
            Some(reply) => format!("{} {reply}", self.stage.word()),
            None => self.stage.word().to_owned(),
        }
    }

    /// The error a caller gets, with these details as its log.
    #[must_use]
    pub fn error(self, kind: Failure, code: &'static str) -> CallError {
        match kind {
            Failure::Retry => CallError::retry(code, self.details()),
            Failure::Permanent => CallError::permanent(code, self.details()),
            Failure::Halt => CallError::halt(code, self.details()),
        }
    }

    /// The failure an error describes, when a mail server caused it.
    #[must_use]
    pub fn of(error: &CallError) -> Option<Self> {
        let (word, reply) = match error.log.split_once(' ') {
            Some((word, reply)) => (word, Some(reply.parse::<u16>().ok()?)),
            None => (error.log.as_str(), None),
        };
        let is_reply = reply.is_none_or(|reply| (200..600).contains(&reply));
        let stage = Stage::ALL.into_iter().find(|stage| stage.word() == word)?;
        is_reply.then_some(Self { stage, reply })
    }
}

/// ` (EAUTH 535)` for an error a mail server caused, and nothing for any other: the part the old alert mail put behind
/// "The mail server did not accept the research alert".
#[must_use]
pub fn details_of(error: &CallError) -> String {
    MailFailure::of(error).map_or_else(String::new, |failure| format!(" ({})", failure.details()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_travels_in_the_log_and_comes_back() {
        let login = MailFailure::at(Stage::Auth, Some(535));
        let error = login.error(Failure::Halt, codes::LOGIN_REFUSED);
        assert_eq!(
            (error.kind, error.log.as_str()),
            (Failure::Halt, "EAUTH 535")
        );
        assert_eq!(MailFailure::of(&error), Some(login));
        assert_eq!(details_of(&error), " (EAUTH 535)");
        let away =
            MailFailure::at(Stage::Connection, None).error(Failure::Retry, codes::NOT_REACHED);
        assert_eq!(details_of(&away), " (ECONNECTION)");
    }

    #[test]
    fn any_other_log_gives_no_details() {
        for log in [
            "",
            "the deadline passed",
            "EAUTH",
            "EAUTH five",
            "EAUTH 99",
            "EAUTH 535 extra",
            "eauth 535",
        ] {
            let error = CallError::retry("x", log);
            let expected = if log == "EAUTH" { " (EAUTH)" } else { "" };
            assert_eq!(details_of(&error), expected, "{log:?}");
        }
    }
}
