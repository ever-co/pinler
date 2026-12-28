// SPDX-License-Identifier: Apache-2.0
//! The projects of a workspace.

use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError, Nothing};
use ever_pinler_core::id::{IdGenerator, WorkspaceId};
use ever_pinler_core::problem::Problem;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::new_project::NewProject;

/// How many ids one question may carry.
pub const MAX_IDS: usize = 100;

/// How many projects a page has when nobody says it.
pub const DEFAULT_PAGE: u64 = 50;

/// How many projects a page has at most.
pub const MAX_PAGE: u64 = 200;

/// A project.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct ProjectId(pub Uuid);

impl ProjectId {
    /// A new id from the generator.
    #[must_use]
    pub fn new(ids: &dyn IdGenerator) -> Self {
        Self(ids.next())
    }

    /// The plain id, as a column holds it.
    #[must_use]
    pub const fn uuid(self) -> Uuid {
        self.0
    }
}

impl From<Uuid> for ProjectId {
    fn from(id: Uuid) -> Self {
        Self(id)
    }
}

impl std::fmt::Display for ProjectId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

/// A site somebody works on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Project {
    /// Its id.
    pub id: ProjectId,
    /// The workspace it belongs to.
    pub workspace_id: WorkspaceId,
    /// What people call it.
    pub name: String,
    /// The host name of the site, in lower case.
    pub domain: String,
    /// The country the site is measured in, as two capital letters.
    pub market: String,
    /// The language it is measured in, for example `en` or `pt-BR`.
    pub language: String,
    /// When it was made.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub created_at: OffsetDateTime,
}

/// The time zone of a project nobody chose one for.
pub const UTC: &str = "UTC";

/// The time zone a project goes by: when its day begins, and what "Monday at 08:00" means in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TimeZone {
    /// Its name in the IANA list, such as `Europe/Berlin`. The module keeps no name that is not in the list.
    pub name: String,
    /// Whether somebody chose it. Nobody did: it is [`UTC`], and a page that shows a time says so.
    pub is_chosen: bool,
}

impl From<Option<String>> for TimeZone {
    /// Of the name somebody chose, or UTC.
    fn from(chosen: Option<String>) -> Self {
        Self {
            is_chosen: chosen.is_some(),
            name: chosen.unwrap_or_else(|| UTC.to_owned()),
        }
    }
}

/// A part of the list of projects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectPage {
    /// How many, 1 to [`MAX_PAGE`].
    pub limit: u64,
    /// How many of the newest are left out.
    pub offset: u64,
}

impl ProjectPage {
    /// Refuses a page outside its limits. Whoever implements [`Projects`] asks this first.
    pub fn check(self) -> Answer<()> {
        if (1..=MAX_PAGE).contains(&self.limit) {
            return Ok(());
        }
        let log = format!(
            "a page of {} projects, and 1 to {MAX_PAGE} are given",
            self.limit
        );
        Err(CallError::permanent("out_of_range", log))
    }
}

impl Default for ProjectPage {
    fn default() -> Self {
        Self {
            limit: DEFAULT_PAGE,
            offset: 0,
        }
    }
}

/// How a project is held until the transaction of the caller ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Hold {
    /// It stays as it is. Others may hold it in the same way.
    Shared,
    /// Nobody else holds it, so of two callers the second one waits for the first.
    Alone,
}

/// Which project is held, and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HoldProject {
    /// The project.
    pub id: ProjectId,
    /// How.
    pub hold: Hold,
}

/// The refusal for a project that does not exist or belongs to another workspace. Nobody learns which.
#[must_use]
pub fn project_not_found() -> Problem {
    Problem::not_found("Project was not found.")
}

/// Refuses a question with more than [`MAX_IDS`] ids. Whoever implements [`Projects`] asks this first.
pub fn check_count(ids: &[ProjectId]) -> Answer<()> {
    if ids.len() <= MAX_IDS {
        return Ok(());
    }
    let log = format!("{} projects, and at most {MAX_IDS} are answered", ids.len());
    Err(CallError::permanent("too_many", log))
}

contract! {
    /// The projects of the workspace a call is for.
    pub trait Projects = "projects.registry" @ 1, Service {
        /// A project of this workspace, or [`project_not_found`].
        fn find(ProjectId) -> Result<Project, Problem> as "find", resend Safe;
        /// The projects with these ids, at most [`MAX_IDS`], **of any workspace**, in the same order and each one once.
        /// An id no project has is left out.
        ///
        /// Only for a module with a permission of its own for each of them, as a report of an agency has one for each of
        /// its sources. Everyone else asks for one with `find`.
        fn find_in_any_workspace(Vec<ProjectId>) -> Vec<Project>
            as "find-in-any-workspace", resend Safe;
        /// The workspace of a project, for work that starts with its id alone: a delivery, for example. It opens nothing
        /// to a caller.
        fn workspace_of(ProjectId) -> Option<WorkspaceId> as "workspace-of", resend Safe;
        /// A project of this workspace that stays as it is until the transaction of the caller ends, or
        /// [`project_not_found`].
        fn hold(in transaction, HoldProject) -> Result<Project, Problem> as "hold", resend Safe;
        /// Makes a project, or says what is wrong with its details, or that a visitor needs an account for one more.
        fn create(NewProject) -> Result<Project, Problem> as "create", resend Never;
        /// The projects of this workspace, the newest first.
        fn list(ProjectPage) -> Vec<Project> as "list", resend Safe;
        /// The time zone of a project of this workspace, or [`project_not_found`].
        ///
        /// Whoever plans something asks each time it plans the next step, and never keeps the answer: a person may have
        /// chosen another one since.
        fn time_zone(ProjectId) -> Result<TimeZone, Problem> as "time-zone", resend Safe;
        /// How many projects this workspace has.
        fn count(Nothing) -> u64 as "count", resend Safe;
    }
}
