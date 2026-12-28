// SPDX-License-Identifier: Apache-2.0
//! The few words of SMTP a sender of mail needs (RFC 5321, 4954, 3207), over a connection the host opens.
//!
//! Two promises stand here, and the types keep them:
//!
//! - **Nothing leaves openly.** A server that begins openly is asked for its encryption and for nothing else. When it
//!   offers none the talk ends with [`Trouble::NoEncryption`]. There is no way on without it, so nobody on the way can
//!   take the offer away and read the password.
//! - **It is clear when a mail may have gone.** A server takes a mail with the line that ends it. Whatever breaks before
//!   that line begins to leave is [`Trouble::Broken`]: nothing was taken. Whatever breaks from then on is
//!   [`Trouble::Lost`]: nobody knows.

mod mail;
mod reply;
mod talk;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

use ever_pinler_plugin_api::outbound::OutboundError;

pub use reply::Reply;
pub use talk::{Encryption, Server, Talk};

/// Where in the talk something happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    /// The server says its first words, or answers who we are.
    Greeting,
    /// It is asked to encrypt.
    Encryption,
    /// User name and password.
    SignIn,
    /// The address the mail comes from.
    Sender,
    /// The address it goes to.
    Recipient,
    /// The mail is announced and its text leaves.
    Text,
    /// The line that ends the mail has left.
    End,
}

impl Step {
    /// The step in a log.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Greeting => "greeting",
            Self::Encryption => "encryption",
            Self::SignIn => "sign-in",
            Self::Sender => "sender",
            Self::Recipient => "recipient",
            Self::Text => "text",
            Self::End => "end",
        }
    }
}

/// Why a mail was not taken, or why nobody knows. Nothing here holds a word of the server beside its numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// No encrypted connection came about. Nothing left.
    NotOpened(OutboundError),
    /// The server offers no encryption. Nothing left, not even the user name.
    NoEncryption,
    /// The server offers no way to sign in that we know.
    NoSignIn,
    /// The mail or an address has a form that no server takes safely. Nothing of it left.
    NotAMail,
    /// The server said no at this step. Nothing was taken.
    Refused(Step, Reply),
    /// The line broke, or the server said something that fits no talk. Nothing was taken.
    Broken(Step),
    /// The mail was handed over whole, and no answer came. The server may have taken it.
    Lost,
}
