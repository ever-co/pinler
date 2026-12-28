// SPDX-License-Identifier: Apache-2.0
//! What one workspace may hold at once. A name server that never answers holds a place for many seconds, and a server that
//! says one byte a minute holds a connection to its end. Without a share of its own, one workspace could hold up the calls
//! and the mail of all the others with a server it typed in.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_plugin_api::outbound::LookupGate;
use tokio::sync::Semaphore;

use crate::lookups::SHARED_PLACES;

/// Connections of one workspace to mail servers at once.
const CONNECTIONS: usize = 5;
/// A workspace takes one place out of so many in a line for look-ups, and at least one.
const WORKSPACES_IN_A_LINE: usize = 8;

/// What a share is a share of.
#[derive(Debug, PartialEq, Eq, Hash)]
enum Of {
    /// Connections to mail servers.
    Connections,
    /// Look-ups in the line of a gate, or in the one of all calls that name none.
    Lookups(Option<(String, u16)>),
}

/// The shares that are in use. One that is idle goes, so the list is never longer than the work that is going on.
#[derive(Debug, Default)]
pub(crate) struct Shares(Mutex<HashMap<(WorkspaceId, Of), Arc<Semaphore>>>);

impl Shares {
    /// The connections this workspace may have to mail servers.
    pub(crate) fn connections(&self, workspace: WorkspaceId) -> Arc<Semaphore> {
        self.places(workspace, Of::Connections, CONNECTIONS)
    }

    /// The look-ups this workspace may have in the line of this gate.
    pub(crate) fn lookups(
        &self,
        workspace: WorkspaceId,
        gate: Option<&LookupGate>,
    ) -> Arc<Semaphore> {
        let all = gate.map_or(SHARED_PLACES, |gate| usize::from(gate.places));
        let line = Of::Lookups(gate.map(|gate| (gate.name.clone(), gate.places)));
        self.places(workspace, line, (all / WORKSPACES_IN_A_LINE).max(1))
    }

    fn places(&self, workspace: WorkspaceId, of: Of, places: usize) -> Arc<Semaphore> {
        let mut shares = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // Whoever holds a place or waits for one has a copy.
        shares.retain(|_, places| Arc::strong_count(places) > 1);
        let known = shares.entry((workspace, of));
        let places = known.or_insert_with(|| Arc::new(Semaphore::new(places)));
        Arc::clone(places)
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    const ACME: WorkspaceId = WorkspaceId(Uuid::from_u128(1));
    const BIRCH: WorkspaceId = WorkspaceId(Uuid::from_u128(2));

    #[test]
    fn a_workspace_keeps_its_share_as_long_as_it_holds_a_place() {
        let shares = Shares::default();
        let held = shares.connections(ACME).try_acquire_owned();
        let held = held.expect("a place");
        let same = shares.connections(ACME);
        assert_eq!(same.available_permits(), CONNECTIONS - 1);
        let other = shares.connections(BIRCH);
        assert_eq!(other.available_permits(), CONNECTIONS);
        assert_eq!(shares.0.lock().expect("a lock").len(), 2);

        drop((held, same, other));
        assert_eq!(shares.connections(ACME).available_permits(), CONNECTIONS);
        assert_eq!(shares.0.lock().expect("a lock").len(), 1, "birch is gone");
    }

    #[test]
    fn every_line_for_look_ups_has_a_share_of_its_own() {
        let shares = Shares::default();
        let gate = |places| LookupGate {
            name: "net.tcp".into(),
            places,
            wait_ms: 1,
        };
        let held = shares.lookups(ACME, None).try_acquire_owned();
        assert!(held.is_ok());
        assert_eq!(shares.lookups(ACME, None).available_permits(), 15);
        assert_eq!(shares.lookups(BIRCH, None).available_permits(), 16);
        let of_mail = shares.lookups(ACME, Some(&gate(16)));
        assert_eq!(of_mail.available_permits(), 2);
        let of_a_short_line = shares.lookups(ACME, Some(&gate(3)));
        assert_eq!(of_a_short_line.available_permits(), 1);
    }
}
