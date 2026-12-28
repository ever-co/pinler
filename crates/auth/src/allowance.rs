// SPDX-License-Identifier: Apache-2.0
//! Whose allowance a call of the free tools counts against.

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::principal::{Caller, Principal, WorksFor};

/// Who shares one allowance of what the installation gives away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AllowanceOf {
    /// Everybody in the network the request comes from.
    Network,
    /// Everybody who works in this workspace.
    Workspace(WorkspaceId),
}

impl AllowanceOf {
    /// Whose allowance a caller uses. Somebody who started without an account counts as a stranger, so nobody gets a
    /// second allowance by starting again.
    #[must_use]
    pub const fn caller(caller: Option<&Principal>) -> Self {
        let Some(principal) = caller else {
            return Self::Network;
        };
        match principal.caller {
            Caller::Visitor { .. }
            | Caller::PublicLink { .. }
            | Caller::Assistant {
                works_for: WorksFor::Visitor(_),
                ..
            } => Self::Network,
            _ => Self::Workspace(principal.workspace.id),
        }
    }
}
