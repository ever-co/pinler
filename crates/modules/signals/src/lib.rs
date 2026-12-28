// SPDX-License-Identifier: Apache-2.0
//! What changed at the companies, pages, repositories and topics a project watches.
//!
//! This crate holds the kinds of signals so far: each is one file in `data/kinds`, and [`kind::Kind`] says what can
//! stand in it. The watches, the looks and the pages come on top of it.

pub mod kind;
pub mod post_link;
