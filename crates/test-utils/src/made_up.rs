// SPDX-License-Identifier: Apache-2.0
//! Time, ids and callers that are the same in every run.

use std::sync::atomic::{AtomicU64, Ordering};

use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::Call;
use ever_pinler_core::id::{CallId, IdGenerator, WorkspaceId};
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Caller, Principal, Workspace, WorkspaceKind};
use time::macros::datetime;
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

/// When a test starts: a Monday morning.
pub const TEST_NOW: OffsetDateTime = datetime!(2026-03-02 09:00 UTC);

/// A clock that shows [`TEST_NOW`] until the test moves it.
#[must_use]
pub const fn test_clock() -> FixedClock {
    FixedClock::at(TEST_NOW)
}

/// Ids that count up: the first one ends in 1, the second in 2.
#[derive(Debug, Default)]
pub struct CountedIds(AtomicU64);

impl CountedIds {
    /// The id this generator gives as number `count`.
    #[must_use]
    pub const fn nth(count: u64) -> Uuid {
        /// The time part, the version and the variant of a version 7 id.
        const FORM: u128 = 0x0195_5000_0000_7000_8000_0000_0000_0000;
        Uuid::from_u128(FORM + count as u128)
    }
}

impl IdGenerator for CountedIds {
    fn next(&self) -> Uuid {
        let before = self.0.fetch_add(1, Ordering::Relaxed);
        Self::nth(before + 1)
    }
}

/// Two workspaces that know nothing of each other, Acme and Birch.
#[must_use]
pub const fn two_workspaces() -> [Workspace; 2] {
    let acme = Workspace {
        id: WorkspaceId(CountedIds::nth(0xACE)),
        name: WorkspaceName::from_static("acme"),
        kind: WorkspaceKind::Team,
    };
    let birch = Workspace {
        id: WorkspaceId(CountedIds::nth(0xB19C)),
        name: WorkspaceName::from_static("birch"),
        kind: WorkspaceKind::Team,
    };
    [acme, birch]
}

/// Whoever holds the key of the operator, working in this workspace.
#[must_use]
pub fn operator_of(workspace: &Workspace) -> Principal {
    Principal {
        workspace: workspace.clone(),
        caller: Caller::OperatorKey,
    }
}

/// A call of a service for this workspace, as the host makes it. The caller waits for a minute.
#[must_use]
pub fn call_in(workspace: &Workspace) -> Call {
    let deadline = TEST_NOW + Duration::MINUTE;
    Call::new(CallId(CountedIds::nth(0xCA11)), deadline).in_workspace(workspace.id, workspace.kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_count_up_and_look_like_real_ones() {
        let ids = CountedIds::default();
        let (first, second) = (ids.next(), ids.next());
        assert_eq!(first, CountedIds::nth(1));
        assert_eq!(first.get_version_num(), 7);
        assert!(first < second);
    }

    #[test]
    fn a_call_keeps_the_selected_workspace_and_its_kind() {
        let [team, mut demo] = two_workspaces();
        demo.kind = WorkspaceKind::Demo;
        for workspace in [team, demo] {
            let scope = call_in(&workspace).workspace.expect("a scoped call");
            assert_eq!(scope.id, workspace.id);
            assert_eq!(scope.kind, workspace.kind);
        }
    }

    #[test]
    fn the_two_workspaces_differ() {
        let [acme, birch] = two_workspaces();
        assert_ne!(acme.id, birch.id);
        assert_ne!(acme.name, birch.name);
        assert_eq!(operator_of(&birch).workspace.id, birch.id);
    }
}
