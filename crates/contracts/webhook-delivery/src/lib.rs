// SPDX-License-Identifier: Apache-2.0
//! The seam through which Pinler tells the site of a customer that something happened.
//!
//! A module signs one event for one site with the secret of the webhook ([`Delivery::sign`]), twice: the standard way
//! for webhooks, and the way the docs of the first release describe, because customers' sites were written from those
//! docs. A provider sends it with both sets of headers and gives back the status the site answered; whether the site
//! took it is [`Answered::delivered`]. When no answer came, the error says why in the words a person read before. The
//! secret stays with the module: no provider sees it. While a site changes to a new secret, the module signs with both
//! ([`Secrets::changing`]), so no event is refused in between.
//!
//! A repeat carries the id of the first try, so a site can skip it; that is why a lost answer may be sent again.
//! Retries on a schedule, and the record a person sees, belong to the module.

pub mod failure;
pub mod signature;
#[cfg(feature = "testing")]
pub mod testing;

mod delivery;
mod secret;

pub use delivery::{Answered, Delivery, DeliveryId, EventName, Look, Looked, Signed, WordError};
pub use secret::{SecretError, Secrets, WebhookSecret};

use ever_pinler_core::contract;

contract! {
    /// Sends events to the sites of customers.
    pub trait WebhookDelivery = "webhook-delivery" @ 1, Contribution {
        /// Sends one event to one site and gives back the status it answered. A site that took it answered 2xx.
        fn deliver(Delivery) -> Answered as "deliver", resend Safe;

        /// Looks up where an address leads and sends nothing, so that whoever saves it learns at once that no event can go
        /// there. It promises nothing for later: every delivery looks again.
        fn look(Look) -> Looked as "look", resend Safe;
    }
}
