// SPDX-License-Identifier: Apache-2.0
//! The seam through which an alert leaves Pinler, `alert.sink@1`.
//!
//! The inbox of a project needs no channel. Any other place an alert goes, such as mail or a webhook, is a plugin of this
//! contract that the operator loads and grants to workspaces. The module of alerts hands a channel one
//! [`AlertDelivery`]: the event as the bytes a channel has always received, its nine keys in their order, and the same
//! event read, so a channel that writes the bytes and one that writes a message from the fields say the same thing.
//! [`AlertDelivery::check`] refuses the two when they disagree.
//!
//! A channel answers with a [`Receipt`], try later or never ([`Failure`](ever_pinler_core::contract::Failure)), within
//! [`failure::ANSWER_SECONDS`]. A receipt may name recipients the other end refused while it took the alert for others. A delivery may come again after a lost answer: the same event id gives one receipt
//! at the other end. A channel learns no workspace, no workspace name and no credential: the call carries no workspace.
//! Its id and its name ([`AlertSink::about`]) and whether its settings hold ([`AlertSink::check_settings`]) are read
//! when the module of alerts loads the channels the operator listed.

pub mod failure;
#[cfg(feature = "testing")]
pub mod testing;

mod event;

use ever_pinler_core::contract;
use ever_pinler_core::contract::Nothing;

pub use event::{AlertDelivery, AlertEvent, Receipt, SinkAbout, VERSION};

contract! {
    /// Takes alerts out of Pinler, to one channel the operator set up.
    pub trait AlertSink = "alert.sink" @ 1, Contribution {
        /// Delivers one alert. The same event again gives no second receipt.
        fn deliver(AlertDelivery) -> Receipt as "deliver", resend Safe;
        /// The id and the name of the channel. It reads no setting and asks nobody.
        fn about(Nothing) -> SinkAbout as "about", resend Safe;
        /// Whether the settings of the channel hold. Settings that do not hold are a halt that says what the operator
        /// sets.
        fn check_settings(Nothing) -> Nothing as "check-settings", resend Safe;
    }
}
