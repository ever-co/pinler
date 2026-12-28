// SPDX-License-Identifier: Apache-2.0
//! Events for servers of others: what a module says about one of its events that may leave Pinler, and what other modules
//! ask the module `receivers`, `receivers.send@1`.
//!
//! An event may leave when its type names [`Audience::Webhooks`](ever_pinler_events_api::Audience::Webhooks). The crate of
//! that type then says once how it reads outside, as an [`OutsideEventDecl`], and the module registers it with
//! `registrar.says(…)`. The list of events a person ticks, the example of each and the documentation are made of these
//! declarations, so an event of a new module appears there by itself. [`outside_problems`] and [`shared_names`] keep a
//! server from starting with one that is missing or contradicts itself.
//!
//! With the feature `testing` there is the table of all events that leave, for the test of whoever declares one, a fake in
//! memory, and the suite that the fake and the module both pass.

mod check;
mod event;
mod outside;
mod send;
#[cfg(feature = "testing")]
pub mod testing;

pub use check::{NEVER_OUTSIDE, outside_problems, shared_names};
pub use event::{ReceiverStopped, StoppedBecause, outside_events};
pub use outside::{ExampleEvent, OutsideEventDecl, SAYS_LENGTH, STEP, TEST};
pub use send::{
    AskReceivers, KEY_LENGTH, PersonDetail, ReceiverId, ReceiverLine, ReceiverState, ReceiversSend,
    SentEventId, TellReceiver, ToldReceiver, WORDS_LENGTH, receiver_not_found,
};
