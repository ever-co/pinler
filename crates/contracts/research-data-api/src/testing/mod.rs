// SPDX-License-Identifier: Apache-2.0
//! For tests: `research.data@1` read from a file, which keeps what it was asked, and the suite that the fake and the
//! module both pass.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
mod fake;

pub use fake::{FakeResearchData, SAMPLE, Sample, SampleProject};
