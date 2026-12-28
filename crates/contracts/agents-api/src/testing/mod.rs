// SPDX-License-Identifier: Apache-2.0
//! `agents.runs@1` in memory, and the suite that the fake and the module both pass. Each case wants a bench of its own.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "a suite stops where it fails"
)]

mod conformance;
mod fake;

pub use conformance::{
    RunsBench, keeping_apart, pricing, reading, refusing, showing_a_plan, starting, stopping,
    undoing,
};
pub use fake::{FakeRuns, Prepared, plan};
