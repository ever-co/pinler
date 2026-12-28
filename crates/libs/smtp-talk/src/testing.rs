// SPDX-License-Identifier: Apache-2.0
//! For tests: a mail server that answers as a test tells it to and keeps every mail it took.
//!
//! [`Conversation`] is what it says to the bytes it hears, and knows no network. [`PlayedServer`] is also the
//! [`Wires`] of a plugin, with the server in memory at the other end. A test with real sockets feeds the same
//! conversation from a listener of its own.
#![expect(
    clippy::expect_used,
    reason = "only tests use this module, and a test stops where it fails"
)]

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ever_pinler_core::async_trait;
use ever_pinler_plugin_api::outbound::{OutboundError, Reason};
use ever_pinler_plugin_api::wire::{PlainWire, Wire, WireTarget, Wires, may_leave_openly};

use crate::Step;

/// The server gives its answers in pieces this small, as a slow line does.
const PIECE: usize = 7;

/// What the server does otherwise than usual, once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Does {
    /// It does not open the connection, for this reason.
    NotOpen(Reason),
    /// It says this at the step, and nothing changes.
    Says(Step, &'static str),
    /// It ends the connection at the step, without an answer. At [`Step::End`] it has taken the mail by then.
    Ends(Step),
    /// The line breaks while the text of the mail leaves.
    BreaksInside,
}

/// A mail as it reached the server.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Received {
    /// The address behind `MAIL FROM`.
    pub from: String,
    /// The addresses behind `RCPT TO`.
    pub to: Vec<String>,
    /// The mail, without the dots that were added on the way.
    pub mail: Vec<u8>,
    /// Whether the line was encrypted when it came.
    pub was_encrypted: bool,
}

#[derive(Default)]
struct State {
    next: Option<Does>,
    received: Vec<Received>,
    /// User names with their passwords.
    logins: Vec<(String, String)>,
    /// Every line that came before the encryption.
    openly: Vec<String>,
    conversations: usize,
}

/// The server. A copy is the same one.
#[derive(Clone)]
pub struct PlayedServer {
    /// Whether it offers to encrypt when it is asked.
    offers_encryption: bool,
    /// The ways to sign in that it offers.
    ways: &'static str,
    state: Arc<Mutex<State>>,
}

impl Default for PlayedServer {
    fn default() -> Self {
        Self {
            offers_encryption: true,
            ways: "PLAIN LOGIN",
            state: Arc::default(),
        }
    }
}

impl PlayedServer {
    /// One that never encrypts.
    #[must_use]
    pub fn without_encryption() -> Self {
        Self {
            offers_encryption: false,
            ..Self::default()
        }
    }

    /// One with these ways to sign in.
    #[must_use]
    pub fn with_ways(ways: &'static str) -> Self {
        Self {
            ways,
            ..Self::default()
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What it does in the next conversation.
    pub fn next(&self, does: Does) {
        self.state().next = Some(does);
    }

    /// Every mail it took.
    #[must_use]
    pub fn received(&self) -> Vec<Received> {
        self.state().received.clone()
    }

    /// Every user name with its password, in their order.
    #[must_use]
    pub fn logins(&self) -> Vec<(String, String)> {
        self.state().logins.clone()
    }

    /// Everything it was told before the encryption.
    #[must_use]
    pub fn heard_openly(&self) -> Vec<String> {
        self.state().openly.clone()
    }

    /// How many conversations began.
    #[must_use]
    pub fn conversations(&self) -> usize {
        self.state().conversations
    }

    /// Begins a conversation, or says why it does not open the connection.
    pub fn begin(&self, is_encrypted: bool) -> Result<Conversation, Reason> {
        let does = {
            let mut state = self.state();
            let does = state.next.take();
            if let Some(Does::NotOpen(reason)) = does {
                return Err(reason);
            }
            state.conversations += 1;
            does
        };
        Ok(Conversation {
            server: self.clone(),
            does,
            is_encrypted,
            waits_for: Waits::Command,
            heard: Vec::new(),
            mail: Received::default(),
        })
    }
}

/// What the server says, and what it does then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    /// Its words. Empty when it says nothing yet.
    pub words: String,
    /// What follows.
    pub then: Then,
}

/// What follows the words of the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Then {
    /// It listens.
    Listens,
    /// It encrypts the line.
    Encrypts,
    /// It ends the line.
    Ends,
}

fn says(words: impl Into<String>) -> Said {
    let words = format!("{}\r\n", words.into());
    let then = Then::Listens;
    Said { words, then }
}

const NOTHING: Said = Said {
    words: String::new(),
    then: Then::Listens,
};

const ENDS: Said = Said {
    words: String::new(),
    then: Then::Ends,
};

/// What the next line is.
enum Waits {
    Command,
    User,
    Password(String),
    Text,
}

/// The side of the server in one conversation.
pub struct Conversation {
    server: PlayedServer,
    does: Option<Does>,
    is_encrypted: bool,
    waits_for: Waits,
    heard: Vec<u8>,
    mail: Received,
}

impl Conversation {
    /// Its first words.
    pub fn greets(&mut self) -> Said {
        self.at(Step::Greeting, "220 mail.test made up")
    }

    /// The line is encrypted from here on.
    pub fn is_encrypted_now(&mut self) {
        self.is_encrypted = true;
    }

    /// What it says to these bytes. It answers line by line, and a mail at its end.
    pub fn hears(&mut self, bytes: &[u8]) -> Said {
        self.heard.extend_from_slice(bytes);
        let mut words = String::new();
        while let Some(line) = self.line() {
            let said = self.hears_line(&line);
            words.push_str(&said.words);
            if said.then != Then::Listens {
                let then = said.then;
                return Said { words, then };
            }
        }
        let then = Then::Listens;
        Said { words, then }
    }

    /// Whether the line breaks now, while the text leaves.
    #[must_use]
    pub fn breaks(&self) -> bool {
        let is_text = matches!(self.waits_for, Waits::Text);
        is_text && self.does == Some(Does::BreaksInside)
    }

    /// The next line without its end. In a mail only a whole line break ends one.
    fn line(&mut self) -> Option<Vec<u8>> {
        let end = self.heard.windows(2).position(|two| two == b"\r\n")?;
        let line = self.heard.drain(..end + 2).take(end).collect();
        Some(line)
    }

    /// The usual words at this step, or what the test asked for.
    fn at(&self, step: Step, usual: &str) -> Said {
        match self.does {
            Some(Does::Says(wanted, words)) if wanted == step => says(words),
            Some(Does::Ends(wanted)) if wanted == step => ENDS,
            _ => says(usual),
        }
    }

    fn is_usual(&self, step: Step) -> bool {
        !matches!(self.does, Some(Does::Says(at, _) | Does::Ends(at)) if at == step)
    }

    fn hears_line(&mut self, line: &[u8]) -> Said {
        if matches!(self.waits_for, Waits::Text) {
            return self.hears_text(line);
        }
        let line = String::from_utf8_lossy(line).into_owned();
        if !self.is_encrypted {
            self.server.state().openly.push(line.clone());
        }
        match std::mem::replace(&mut self.waits_for, Waits::Command) {
            Waits::User => {
                self.waits_for = Waits::Password(unpacked(&line));
                self.at(Step::SignIn, "334 UGFzc3dvcmQ6")
            }
            Waits::Password(user) => self.signs_in(user, unpacked(&line)),
            Waits::Command | Waits::Text => self.hears_command(&line),
        }
    }

    fn hears_command(&mut self, line: &str) -> Said {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word.to_ascii_uppercase().as_str() {
            "EHLO" => says(self.abilities()),
            "STARTTLS" => {
                let said = self.at(Step::Encryption, "220 go on");
                let is_usual = self.is_usual(Step::Encryption);
                let then = if is_usual { Then::Encrypts } else { said.then };
                Said { then, ..said }
            }
            "AUTH" => self.hears_auth(rest),
            "MAIL" => {
                self.mail.from = address_in(rest);
                self.at(Step::Sender, "250 2.1.0 fine")
            }
            "RCPT" => {
                self.mail.to.push(address_in(rest));
                self.at(Step::Recipient, "250 2.1.5 fine")
            }
            "DATA" => {
                if self.is_usual(Step::Text) {
                    self.waits_for = Waits::Text;
                }
                self.at(Step::Text, "354 go on")
            }
            "QUIT" => Said {
                then: Then::Ends,
                ..says("221 goodbye")
            },
            _ => says("502 5.5.1 not known"),
        }
    }

    fn abilities(&self) -> String {
        if self.is_encrypted {
            return format!("250-mail.test\r\n250-AUTH {}\r\n250 HELP", self.server.ways);
        }
        if self.server.offers_encryption {
            return "250-mail.test\r\n250-STARTTLS\r\n250 HELP".to_owned();
        }
        // It offers the sign-in openly, as a server does that nobody should trust.
        "250-mail.test\r\n250-AUTH PLAIN LOGIN\r\n250 HELP".to_owned()
    }

    fn hears_auth(&mut self, rest: &str) -> Said {
        let (way, packed) = rest.split_once(' ').unwrap_or((rest, ""));
        if way == "LOGIN" {
            self.waits_for = Waits::User;
            return says("334 VXNlcm5hbWU6");
        }
        let both = unpacked(packed);
        let mut parts = both.split('\0').skip(1).map(str::to_owned);
        let (user, password) = (parts.next(), parts.next());
        self.signs_in(user.unwrap_or_default(), password.unwrap_or_default())
    }

    fn signs_in(&self, user: String, password: String) -> Said {
        self.server.state().logins.push((user, password));
        self.at(Step::SignIn, "235 2.7.0 welcome")
    }

    fn hears_text(&mut self, line: &[u8]) -> Said {
        if line != b"." {
            let line = line.strip_prefix(b".").unwrap_or(line);
            self.mail.mail.extend_from_slice(line);
            self.mail.mail.extend_from_slice(b"\r\n");
            return NOTHING;
        }
        self.waits_for = Waits::Command;
        let mut mail = std::mem::take(&mut self.mail);
        mail.was_encrypted = self.is_encrypted;
        let is_taken = !matches!(self.does, Some(Does::Says(Step::End, _)));
        if is_taken {
            self.server.state().received.push(mail);
        }
        self.at(Step::End, "250 2.0.0 taken")
    }
}

fn unpacked(text: &str) -> String {
    let bytes = STANDARD.decode(text).expect("base64");
    String::from_utf8(bytes).expect("text")
}

fn address_in(rest: &str) -> String {
    let inside = rest
        .split_once('<')
        .and_then(|(_, rest)| rest.split_once('>'));
    inside.map_or_else(String::new, |(address, _)| address.to_owned())
}

/// A line to the server in memory.
struct Line {
    server: Conversation,
    /// What it said and nobody heard yet.
    said: Vec<u8>,
    is_over: bool,
}

fn closed() -> OutboundError {
    OutboundError::new(Reason::ConnectionClosed, "mail.test: the line ended")
}

impl Line {
    fn to(server: &PlayedServer, is_encrypted: bool) -> Result<Self, OutboundError> {
        let begun = server.begin(is_encrypted);
        let mut server = begun.map_err(|reason| OutboundError::new(reason, "mail.test"))?;
        let greeting = server.greets();
        let mut line = Self {
            server,
            said: Vec::new(),
            is_over: false,
        };
        line.keep(&greeting);
        Ok(line)
    }

    fn keep(&mut self, said: &Said) {
        self.said.extend_from_slice(said.words.as_bytes());
        self.is_over = said.then == Then::Ends;
    }

    fn tell(&mut self, bytes: &[u8]) -> Result<(), OutboundError> {
        if self.is_over || self.server.breaks() {
            self.is_over = true;
            return Err(closed());
        }
        let said = self.server.hears(bytes);
        self.keep(&said);
        Ok(())
    }
}

#[async_trait]
impl Wire for Line {
    async fn send(&mut self, bytes: &[u8]) -> Result<(), OutboundError> {
        self.tell(bytes)
    }

    async fn receive(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        if self.said.is_empty() && !self.is_over {
            return Err(OutboundError::new(Reason::TimedOut, "mail.test is silent"));
        }
        let piece = self.said.len().min(PIECE);
        let piece: Vec<u8> = self.said.drain(..piece).collect();
        Ok((!piece.is_empty()).then_some(piece))
    }
}

#[async_trait]
impl PlainWire for Line {
    async fn say(&mut self, line: &str) -> Result<(), OutboundError> {
        assert!(may_leave_openly(line), "the host keeps this line back");
        self.tell(format!("{line}\r\n").as_bytes())
    }

    async fn hear(&mut self) -> Result<String, OutboundError> {
        let end = self.said.windows(2).position(|two| two == b"\r\n");
        let end = end.ok_or_else(closed)?;
        let line: Vec<u8> = self.said.drain(..end + 2).take(end).collect();
        Ok(String::from_utf8(line).expect("text"))
    }

    async fn encrypt(mut self: Box<Self>) -> Result<Box<dyn Wire>, OutboundError> {
        self.server.is_encrypted_now();
        Ok(self)
    }
}

#[async_trait]
impl Wires for PlayedServer {
    async fn open(&self, _: WireTarget) -> Result<Box<dyn Wire>, OutboundError> {
        Ok(Box::new(Line::to(self, true)?))
    }

    async fn open_plainly(&self, _: WireTarget) -> Result<Box<dyn PlainWire>, OutboundError> {
        Ok(Box::new(Line::to(self, false)?))
    }
}
