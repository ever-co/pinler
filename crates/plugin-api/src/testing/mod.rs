// SPDX-License-Identifier: Apache-2.0
//! For tests of contracts and plugins: the two forms every kit runs in, a client for other servers that answers from
//! recorded exchanges, and the schema a contract publishes.
//!
//! A conformance kit lives in the crate of its contract, behind its own feature `testing`, and is written against
//! [`forms::both_forms`]: whatever passes it in this program passes it through the JSON form another process uses.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod forms;
pub mod recorded;
pub mod schemas;
