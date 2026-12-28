// SPDX-License-Identifier: Apache-2.0
//! What goes wrong, in one shape: the exit code a program reads, the sentence a person reads, and what to type next.

use serde_json::{Map, Value, json};

/// The kinds of failure. Their numbers are the exit codes and never change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The command was not written the way it has to be, or the server refused its input.
    Usage = 2,
    /// There is no key, or the server does not accept it.
    SignedOut = 3,
    /// The server or the person said no.
    Refused = 4,
    /// The thing is not there.
    Missing = 5,
    /// A limit or a budget is used up.
    Limit = 6,
    /// The server or the way to it failed.
    Server = 7,
    /// The work itself was started and failed.
    Run = 8,
}

impl Kind {
    /// The exit code.
    pub(crate) const fn exit_code(self) -> u8 {
        self as u8
    }

    /// The stable word for programs.
    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Usage => "usage",
            Self::SignedOut => "not_signed_in",
            Self::Refused => "refused",
            Self::Missing => "not_found",
            Self::Limit => "limit",
            Self::Server => "server",
            Self::Run => "run_failed",
        }
    }
}

/// One failure.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Failure {
    /// Its kind.
    pub(crate) kind: Kind,
    /// What happened, in a sentence.
    pub(crate) message: String,
    /// What to do or type next.
    pub(crate) next: Vec<String>,
    /// More members for programs, such as the status and the code of the answer.
    pub(crate) more: Map<String, Value>,
}

/// What a command gives back.
pub(crate) type Outcome<T = ()> = Result<T, Failure>;

impl Failure {
    /// A failure with its sentence.
    pub(crate) fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            next: Vec::new(),
            more: Map::new(),
        }
    }

    /// The command was written wrong.
    pub(crate) fn usage(message: impl Into<String>) -> Self {
        Self::new(Kind::Usage, message)
    }

    /// Something on this computer did not work, such as writing a file. It counts as a refusal.
    pub(crate) fn local(message: impl Into<String>) -> Self {
        Self::new(Kind::Refused, message)
    }

    /// Adds what to do next.
    pub(crate) fn next(mut self, advice: impl Into<String>) -> Self {
        self.next.push(advice.into());
        self
    }

    /// Adds a member for programs.
    pub(crate) fn with(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.more.insert(name.to_owned(), value.into());
        self
    }

    /// The document a program reads.
    pub(crate) fn document(&self) -> Value {
        let mut error = json!({
            "kind": self.kind.word(),
            "exitCode": self.kind.exit_code(),
            "message": self.message,
            "next": self.next,
        });
        if let Some(members) = error.as_object_mut() {
            members.extend(self.more.clone());
        }
        json!({ "error": error })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exit_codes_are_the_written_ones() {
        let codes = [
            (Kind::Usage, 2),
            (Kind::SignedOut, 3),
            (Kind::Refused, 4),
            (Kind::Missing, 5),
            (Kind::Limit, 6),
            (Kind::Server, 7),
            (Kind::Run, 8),
        ];
        for (kind, code) in codes {
            assert_eq!(kind.exit_code(), code, "{}", kind.word());
        }
    }

    #[test]
    fn a_program_reads_the_kind_the_code_and_the_advice() {
        let failure = Failure::new(Kind::Missing, "Project was not found.")
            .next("pinler projects")
            .with("status", 404);
        assert_eq!(
            failure.document(),
            json!({ "error": {
                "kind": "not_found",
                "exitCode": 5,
                "message": "Project was not found.",
                "next": ["pinler projects"],
                "status": 404,
            }})
        );
    }
}
