// SPDX-License-Identifier: Apache-2.0
//! For tests: the table of the events that leave, two made-up events, a fake of `receivers.send@1`, and the suite that the
//! fake and the module both pass.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
mod fake;
pub mod made_up;
mod table;

pub use fake::{FakeReceivers, NewReceiver, WaitingEvent};
pub use table::differences_from_table;
