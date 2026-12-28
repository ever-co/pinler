// SPDX-License-Identifier: Apache-2.0
//! Encrypted connections for a language that is no HTTP, such as the one of mail servers. The host opens them through
//! [`Wires`] and checks the server, its address and its certificate before a plugin can write anything.
//!
//! What a plugin gets is a [`Wire`], and a `Wire` is always encrypted. Some servers begin openly and encrypt when they
//! are asked to; for them there is a [`PlainWire`], over which only the words that lead to the encryption leave, and
//! whose one way on is [`PlainWire::encrypt`]. So no sign-in and no mail leaves over an open connection, also not by
//! mistake.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;

use crate::outbound::{AllowedHost, OutboundError, Reason};

/// The ports of mail servers: 465, 587 and 2525 take mail from its sender, 993 and 143 let a mailbox be read. Port 25, over
/// which servers hand mail to each other, is not among them. A connection goes to these alone, whoever named the server.
pub const MAIL_PORTS: [u16; 5] = [465, 587, 2525, 993, 143];

/// What a client says of itself at the beginning, with its own name behind it.
const GREETINGS: [&str; 2] = ["EHLO", "HELO"];
/// What else is said until a connection is encrypted, by a sender of mail and by a reader of a mailbox.
const QUESTIONS: [&str; 4] = ["STARTTLS", "CAPABILITY", "QUIT", "LOGOUT"];

/// The server a connection goes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireTarget {
    /// The name of the server, or its address in the network.
    pub host: String,
    /// The port.
    pub port: u16,
    /// The limits.
    pub options: WireOptions,
}

impl WireTarget {
    /// This server, with the usual limits.
    #[must_use]
    pub fn new(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
            options: WireOptions::default(),
        }
    }

    /// With these limits.
    #[must_use]
    pub fn options(mut self, options: WireOptions) -> Self {
        self.options = options;
        self
    }
}

/// The limits of one connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireOptions {
    /// The longest life of the connection. The lookup of the name counts.
    pub timeout_ms: u64,
    /// The most that is sent.
    pub max_sent: u64,
    /// The most that is read.
    pub max_received: u64,
    /// The servers this connection may go to. The host of a plugin writes its grant here, whatever the plugin wrote.
    pub allowed_hosts: Vec<AllowedHost>,
    /// Whether it may go to a mail server that the operator named in their own network. The host of a plugin writes this
    /// too: only for the operator's own work and for the workspaces of teams, never for a stranger.
    pub may_go_inside: bool,
    /// The workspace it is opened for, which the host of a plugin writes as well. One workspace has only a few
    /// connections at once. One more waits a moment and is then refused, so end a connection that is not needed any more.
    pub workspace: Option<WorkspaceId>,
}

impl Default for WireOptions {
    /// 60 seconds, 26 MB out and 1 MB back: enough to hand over the largest mail.
    fn default() -> Self {
        Self {
            timeout_ms: 60_000,
            max_sent: 26 * 1024 * 1024,
            max_received: 1024 * 1024,
            allowed_hosts: Vec::new(),
            may_go_inside: false,
            workspace: None,
        }
    }
}

/// An encrypted connection to a server whose certificate was checked against its name. It ends when it is dropped, and at
/// the end of its time also when nobody asks for anything.
#[async_trait]
pub trait Wire: Send {
    /// Sends these bytes. After an error a part of them may have arrived.
    async fn send(&mut self, bytes: &[u8]) -> Result<(), OutboundError>;

    /// Waits for the next bytes, as many as have come. None: there will be no more, because the server ended the
    /// connection or because it was cut. That is no error here. Who waits for the answer to something that must not
    /// happen twice does not know then whether it happened.
    async fn receive(&mut self) -> Result<Option<Vec<u8>>, OutboundError>;
}

/// An open connection to a server that encrypts when it is asked to. Anybody on the way can read it and write into it, so
/// it carries only what [`may_leave_openly`], and nothing it says is worth more than a hint.
#[async_trait]
pub trait PlainWire: Send {
    /// Sends one line, without its end. A line that must not leave openly is refused, and nothing of it leaves.
    async fn say(&mut self, line: &str) -> Result<(), OutboundError>;

    /// Waits for the next line, without its end.
    async fn hear(&mut self) -> Result<String, OutboundError>;

    /// Encrypts the connection from here on. It fails when the certificate is not the one of this server, and when
    /// anything more was heard than was asked for, because somebody on the way can have written it.
    async fn encrypt(self: Box<Self>) -> Result<Box<dyn Wire>, OutboundError>;
}

/// Opens connections. Any error means that nothing of the plugin's own has left.
#[async_trait]
pub trait Wires: Send + Sync {
    /// Opens a connection that is encrypted from its first byte.
    async fn open(&self, to: WireTarget) -> Result<Box<dyn Wire>, OutboundError>;

    /// Opens a connection to a server that has to be asked for the encryption. When the server offers none, the
    /// connection has no use: it never carries anything openly.
    async fn open_plainly(&self, to: WireTarget) -> Result<Box<dyn PlainWire>, OutboundError>;
}

/// Opens nothing. It stands where a test or a part of the server has no connections to give.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoWires;

impl NoWires {
    fn refused(to: &WireTarget) -> OutboundError {
        let log = format!("{}: no connections are opened here", to.host);
        OutboundError::new(Reason::HostNotGranted, log)
    }
}

#[async_trait]
impl Wires for NoWires {
    async fn open(&self, to: WireTarget) -> Result<Box<dyn Wire>, OutboundError> {
        Err(Self::refused(&to))
    }

    async fn open_plainly(&self, to: WireTarget) -> Result<Box<dyn PlainWire>, OutboundError> {
        Err(Self::refused(&to))
    }
}

/// Whether a line may leave over an open connection: a greeting with one name behind it, or the question for the abilities
/// of the server, for the encryption or for the end. A reader of a mailbox puts a number before each line, such as `a1`.
#[must_use]
pub fn may_leave_openly(line: &str) -> bool {
    if line.chars().any(char::is_control) {
        return false;
    }
    let words: Vec<&str> = line.split(' ').collect();
    match words.as_slice() {
        [word] => is_one_of(&QUESTIONS, word),
        [first, second] if is_one_of(&GREETINGS, first) => is_a_name(second),
        [first, second] => is_a_number(first) && is_one_of(&QUESTIONS, second),
        _ => false,
    }
}

fn is_one_of(known: &[&str], word: &str) -> bool {
    known.iter().any(|known| known.eq_ignore_ascii_case(word))
}

/// The name of a computer or its address in brackets.
fn is_a_name(word: &str) -> bool {
    let is_of_a_name = |letter: char| letter.is_ascii_alphanumeric() || ".-_:[]".contains(letter);
    !word.is_empty() && word.chars().all(is_of_a_name)
}

/// The number of a line, a letter and digits.
fn is_a_number(word: &str) -> bool {
    let digits = word.strip_prefix(|letter: char| letter.is_ascii_alphabetic());
    digits.is_some_and(|digits| {
        (1..=6).contains(&digits.len()) && digits.chars().all(|digit| digit.is_ascii_digit())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_words_that_lead_to_encryption_leave_openly() {
        for line in [
            "EHLO pinler.example.com",
            "ehlo [192.0.2.7]",
            "starttls",
            "a1 STARTTLS",
            "A0002 CAPABILITY",
            "QUIT",
        ] {
            assert!(may_leave_openly(line), "{line}");
        }
        for line in [
            "",
            "AUTH PLAIN AG1hZGUtdXA=",
            "a1 LOGIN ada made-up",
            "MAIL FROM:<news@example.com>",
            "RCPT TO:<bo@example.com>",
            "DATA",
            "bWFkZS11cA==",
            "LOGIN QUIT",
            "secret STARTTLS",
            "EHLO name made+up/password=",
            "EHLO made+up/password=",
            "QUIT made-up",
            "Subject: about the word STARTTLS",
            "EHLO pinler.example.com\r\nAUTH PLAIN AG1hZGUtdXA=",
            "STARTTLS\n",
        ] {
            assert!(!may_leave_openly(line), "{line}");
        }
    }

    #[test]
    fn mail_between_servers_is_no_port_of_a_sender() {
        assert!(!MAIL_PORTS.contains(&25));
    }
}
