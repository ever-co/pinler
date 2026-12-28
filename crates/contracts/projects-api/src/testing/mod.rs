// SPDX-License-Identifier: Apache-2.0
//! For tests: the fake of this contract, a project to fill it with, and the suite that fake and module both pass.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "only tests use this module, and a test stops where it fails"
)]

pub mod conformance;
mod fake;

pub use fake::FakeProjects;

use crate::NewProject;

/// The details of a made-up site. `count` tells them apart.
#[must_use]
pub fn new_project(count: u32) -> NewProject {
    NewProject {
        name: format!("Site {count}"),
        domain: format!("site{count}.example.com"),
        ..NewProject::default()
    }
}
