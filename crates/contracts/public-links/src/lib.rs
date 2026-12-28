// SPDX-License-Identifier: Apache-2.0
//! Links that open one record without an account, such as the link to a shared report.
//!
//! The module that hands out a kind of link is the one that opens it, so its tokens stay in its tables. The guard asks
//! it on every route for links of that kind and lets the caller read that one record and nothing else. A link that is
//! missing, wrong, ended or replaced gets the one sentence of its module with 404, so nobody learns which it was.
//! With the feature `testing` there is a fake in memory.

mod links;
#[cfg(feature = "testing")]
pub mod testing;

pub use links::{LinkAsked, LinkValue, Linked, PublicLinks};
