// SPDX-License-Identifier: Apache-2.0
//! The rules of assistants against stored plans and addresses, and against a model that obeys every word it reads.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "a test stops where it fails"
)]

mod abilities;
mod addresses;
mod flow;
mod plans;
mod pure;
