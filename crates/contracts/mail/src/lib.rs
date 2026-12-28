// SPDX-License-Identifier: Apache-2.0
//! The seam for mail.
//!
//! One provider per installation sends what modules and plugins write: the sign-in links, invitations, alerts and
//! reports. A caller fills a [`Template`] in, puts the result into a [`Message`] for its recipients and hands it to
//! [`Mail::send`]. Which server, which login and which `From` a message goes out with is the operator's choice, named by
//! the message's [`SenderName`]: the installation's own, or one of its own for alerts.
//!
//! A message is sent once. When the answer of the mail server is lost after the message went out, the caller learns
//! `outcome_unknown` and does not send it again (see [`failure`]).

pub mod failure;
#[cfg(feature = "testing")]
pub mod testing;

mod address;
mod message;
mod template;

use ever_pinler_core::contract;
use ever_pinler_core::contract::Nothing;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use address::{Address, AddressError};
pub use failure::{MailFailure, Stage, details_of};
pub use message::{
    Header, HeaderError, Message, MessageId, MessageIdError, SenderName, SenderNameError,
};
pub use template::{Rendered, Template, TemplateError};

/// What became of a message the mail server took.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Sent {
    /// Its id, the one the caller gave or the one the provider made.
    pub message_id: MessageId,
    /// The recipients the server took.
    pub accepted: Vec<Address>,
    /// The recipients the server refused while it took the others.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rejected: Vec<Address>,
}

/// One sender of the installation, and whether it can send.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SenderState {
    /// Its name.
    pub name: SenderName,
    /// Whether a message can go out with it.
    pub ready: bool,
    /// What the operator has to change, when it cannot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

contract! {
    /// Sends mail for the installation.
    pub trait Mail = "mail" @ 1, Provider {
        /// Sends one message to all its recipients. Once it may have arrived it is never sent again.
        fn send(Message) -> Sent as "send", resend Never;
        /// The senders this provider knows, and whether each can send. It asks no server.
        fn senders(Nothing) -> Vec<SenderState> as "senders", resend Safe;
    }
}
