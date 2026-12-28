// SPDX-License-Identifier: Apache-2.0
//! Assistants that do the work of a plan inside limits.
//!
//! This crate holds the rules so far, in [`domain`]: what a plan may hold, what it costs at most, which addresses may be
//! opened, and what never leaves Pinler. The assistants, their plans, their runs and their pages come on top of it.

pub mod domain;
