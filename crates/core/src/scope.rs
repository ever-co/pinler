// SPDX-License-Identifier: Apache-2.0
//! The workspace a piece of work is limited to.

use crate::id::WorkspaceId;
use crate::principal::Principal;

/// Every store function takes this and filters by it, so no query is written without saying whose rows it wants.
///
/// It is made from a checked [`Principal`], or by the host for work that has no caller: a job, an event, a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TenantScope {
    workspace: WorkspaceId,
}

impl TenantScope {
    /// The scope of a request.
    #[must_use]
    pub const fn of(principal: &Principal) -> Self {
        Self {
            workspace: principal.workspace.id,
        }
    }

    /// The scope of work the host starts for a workspace it has read from its own table.
    #[must_use]
    pub const fn for_workspace(workspace: WorkspaceId) -> Self {
        Self { workspace }
    }

    /// The workspace, as the filter of a query needs it.
    #[must_use]
    pub const fn workspace(&self) -> WorkspaceId {
        self.workspace
    }
}
