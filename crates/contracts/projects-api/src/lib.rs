// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `projects`, and never read from its tables.
//!
//! A project of another workspace is not found, in the same words as one that does not exist. With the feature `testing`
//! there is a fake in memory and the suite that the fake and the module both pass.

mod host_name;
mod new_project;
mod projects;
#[cfg(feature = "testing")]
pub mod testing;

pub use new_project::{DEFAULT_LANGUAGE, DEFAULT_MARKET, NewProject, ProjectDetails, project_name};
pub use projects::{
    DEFAULT_PAGE, Hold, HoldProject, MAX_IDS, MAX_PAGE, Project, ProjectId, ProjectPage, Projects,
    TimeZone, UTC, check_count, project_not_found,
};
