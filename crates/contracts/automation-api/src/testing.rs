// SPDX-License-Identifier: Apache-2.0
//! `automation.enrol@1` and `automation.series@1` in memory, and the suites that every implementation passes.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
mod fake;
mod fake_series;
pub mod series;

pub use fake::{FakeAutomations, MadeUp, MailStands, Told};
pub use fake_series::{FakeSeries, made_up_mark};
