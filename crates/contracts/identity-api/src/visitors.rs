// SPDX-License-Identifier: Apache-2.0
//! What a person may do before they have an account.

use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, Call, CallWorkspace, Nothing};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_core::problem::Problem;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How far a visitor gets without an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisitorLimit {
    /// Projects made in the workspace.
    Projects,
    /// Runs started in it.
    Runs,
    /// Pages in a single audit.
    AuditPages,
}

impl VisitorLimit {
    /// The largest count that is allowed.
    #[must_use]
    pub const fn most(self) -> u32 {
        match self {
            Self::Projects => 3,
            Self::Runs | Self::AuditPages => 10,
        }
    }

    /// The refusal beyond it.
    #[must_use]
    pub fn refusal(self) -> Problem {
        let most = self.most();
        let sentence = match self {
            Self::Projects => format!("Sign up to create more than {most} projects."),
            Self::Runs => format!("Sign up to start more than {most} research runs."),
            Self::AuditPages => format!("Sign up to audit more than {most} pages."),
        };
        Problem::forbidden("ACCOUNT_REQUIRED", sentence)
    }
}

/// The workspace of a call when it belongs to a visitor. Nobody else is counted. Whoever implements the service asks
/// this first; a call without a workspace fails.
pub fn visitor_workspace(call: &Call) -> Answer<Option<WorkspaceId>> {
    call.scope()?;
    let is_visitor = |workspace: &CallWorkspace| workspace.kind == WorkspaceKind::Visitor;
    Ok(call.workspace.filter(is_visitor).map(|one| one.id))
}

/// What a place for a run depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunPlace {
    /// How many pages the run will audit, and 0 when it is no audit.
    pub audit_pages: u32,
}

contract! {
    /// Places for what a visitor starts.
    ///
    /// A module asks inside the transaction that stores the thing, so what was not stored costs no place. In a workspace
    /// of any other kind there is always a place and nothing is counted. A visitor's workspace that `identity` does not
    /// know gets none.
    pub trait Visitors = "identity.visitors" @ 1, Service {
        /// A place for one project, or the refusal a person reads.
        fn take_project(in transaction, Nothing) -> Result<Nothing, Problem>
            as "take-project", resend Never;
        /// A place for one run, or the refusal a person reads. Too many pages are refused before anything is counted.
        fn take_run(in transaction, RunPlace) -> Result<Nothing, Problem>
            as "take-run", resend Never;
    }
}
