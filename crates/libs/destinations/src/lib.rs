// SPDX-License-Identifier: Apache-2.0
//! The engine of destinations, without a database and without a network: it reads playbooks, checks a product against
//! them, places a line in a Markdown list and prepares the exact change a person approves, with its hash.
//!
//! The module `submissions` and the plugins that hand in entries both use it, so one piece of code makes every hash.
//! The cases in `tests/golden/submissions` prove that every function answers as the old one did, apart from the two
//! repairs of the reading of lists: every line keeps its own ending, and an address counts only where it stands alone.

pub mod catalogue;
pub mod check;
mod collation;
pub mod eligibility;
mod form;
pub mod freshness;
pub mod handoff;
pub mod links;
pub mod listing;
pub mod markdown;
pub mod methods;
pub mod prepare;
pub mod registry;
pub mod render;
pub mod summary;

pub use catalogue::{
    Catalogue, LoadError, Source, in_load_order, is_playbook_file, operator_files,
};
pub use collation::{compare_letters, compare_names};
pub use eligibility::{Eligibility, FactSource, UnknownRule, UnmetRule, check_eligibility};
pub use freshness::{effective_automation, is_stale};
pub use prepare::{PrepareInput, change_hash, prepare_submission};
pub use render::{
    EntryProfile, EntryValues, Repository, entry_values, github_repository, render, slugify,
};
