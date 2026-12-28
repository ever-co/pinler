// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `alerts`, `alerts.rules@1`.
//!
//! A task of the server that raises an alert only for the projects that want it, such as the weekly summary of
//! submissions, asks which projects of any workspace have an enabled rule of its kind, and records its run in each of
//! those workspaces. The answer reads across workspaces, so the call is for the installation and never for a workspace:
//! no route of a workspace can reach it. With the feature `testing` there is a fake that reads the rules from a file
//! and keeps what it was asked.

#[cfg(feature = "testing")]
pub mod testing;

use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, Call, CallError};
pub use ever_pinler_core::id::WorkspaceId;
pub use ever_pinler_core::name::AlertKind;
pub use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A project with at least one enabled rule of the kind asked, and the workspace it belongs to.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub struct WatchedProject {
    /// The workspace of the project. Whoever records for the project does it in this workspace.
    pub workspace: WorkspaceId,
    /// The project.
    pub project: ProjectId,
}

/// Refuses a call for a workspace: the answer holds the projects of every workspace, so only a task of the server, which
/// calls for the installation, may ask. Whoever implements [`AlertRules`] asks this first.
pub fn check_installation(call: &Call) -> Answer<()> {
    if call.workspace.is_none() {
        return Ok(());
    }
    let log =
        "the projects with enabled rules are asked for the installation, never for a workspace";
    Err(CallError::permanent("installation_only", log))
}

contract! {
    /// The rules of alerts of every workspace, for the tasks of the server.
    pub trait AlertRules = "alerts.rules" @ 1, Service {
        /// Each project with an enabled rule of this kind once, with its workspace, ordered by workspace and project.
        /// A paused rule counts for nothing; a kind nobody declared has no rules. A call for a workspace is refused, see
        /// [`check_installation`].
        fn projects_with_enabled(AlertKind) -> Vec<WatchedProject>
            as "projects-with-enabled", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use ever_pinler_core::id::CallId;
    use ever_pinler_core::principal::WorkspaceKind;
    use serde_json::json;
    use time::OffsetDateTime;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn the_projects_are_read_and_may_be_asked_again() {
        let operations = <dyn AlertRules as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        assert_eq!(marks, [("projects-with-enabled", Resend::Safe, false)]);
        let name = <dyn AlertRules as Contract>::CONTRACT.to_string();
        assert_eq!(name, "alerts.rules@1");
    }

    #[test]
    fn only_the_installation_asks() {
        let call = Call::new(CallId(Uuid::nil()), OffsetDateTime::UNIX_EPOCH);
        assert_eq!(check_installation(&call), Ok(()));
        let workspace = WorkspaceId(Uuid::max());
        let in_workspace = call.in_workspace(workspace, WorkspaceKind::Team);
        let refused = check_installation(&in_workspace).expect_err("refused");
        assert_eq!(refused.code, "installation_only");
    }

    #[test]
    fn a_watched_project_names_its_workspace() {
        let watched = WatchedProject {
            workspace: WorkspaceId(Uuid::nil()),
            project: ProjectId(Uuid::max()),
        };
        let written = serde_json::to_value(watched).unwrap_or_default();
        let expected = json!({
            "workspace": "00000000-0000-0000-0000-000000000000",
            "project": "ffffffff-ffff-ffff-ffff-ffffffffffff",
        });
        assert_eq!(written, expected);
    }
}
