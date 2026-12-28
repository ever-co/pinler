// SPDX-License-Identifier: Apache-2.0
//! What the plugins of mail services over HTTP share: one call, what a failed one means for a mail, the table of codes a
//! service answers with, and the few texts every service wants in the same form.
//!
//! One rule stands behind all of it: a mail goes out once. Only an answer which says that nothing was taken lets the
//! sender try again. Everything that may have reached the service is
//! [`outcome_unknown`](ever_pinler_mail_sender_api::failure::codes::OUTCOME_UNKNOWN), and nobody sends it again blindly.
//!
//! No log holds a word of the service that could repeat a key or an address: it names the service, the status and the
//! number or the name of the failure.

mod account;
mod call;
mod entries;
mod form;
mod refusals;
mod request;
mod signature;
#[cfg(feature = "testing")]
pub mod testing;
mod text;

pub use account::{filled, key};
pub use call::{ask, hand_over, pause, read_json, sent};
pub use entries::{Entry, read_of};
pub use form::{largest_whole_mail, whole_mail};
pub use refusals::{Refusals, Row, Told};
pub use request::{address, headers, stream_word};
pub use signature::hmac_sha256;
pub use text::{reason_number, sender_line};
