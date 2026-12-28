// SPDX-License-Identifier: Apache-2.0
//! For tests: the suite every mail service passes.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    clippy::panic,
    reason = "only tests use this module, and a test stops where it fails"
)]

mod bench;
pub mod conformance;
mod requests;
mod sending;

pub use bench::{Arrived, Bench, FaultyRequest, ServiceAnswer, TellAbout, ToldKind};
