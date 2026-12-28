// SPDX-License-Identifier: Apache-2.0
//! Whose calls are counted together.

use axum::http::request::Parts;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ever_pinler_core::principal::{CallerKind, Principal, WorksFor};
use ever_pinler_http::ClientAddress;
use sha2::{Digest as _, Sha256};

/// How much of a digest is kept. It is enough to keep callers apart, and it tells nothing about them.
const DIGEST_LENGTH: usize = 22;

/// A caller, as the limits know one: a digest, never the address or the workspace itself.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Caller(String);

impl Caller {
    /// A signed-in caller, such as an agent that works for a workspace, counts as the workspace. Everyone else counts as
    /// their network, a visitor without an account and their assistant too: a new workspace of a visitor brings no new
    /// allowance.
    pub(crate) fn of(parts: &Parts) -> Self {
        let caller = parts.extensions.get::<Principal>();
        let is_visitor = |caller: &Principal| {
            caller.kind() == CallerKind::Visitor
                || matches!(caller.works_for(), Some(WorksFor::Visitor(_)))
        };
        if let Some(caller) = caller.filter(|caller| !is_visitor(caller)) {
            return Self::digest("tenant", &caller.workspace.id.to_string());
        }
        let address = parts.extensions.get::<ClientAddress>();
        let network = address.map_or_else(String::new, |address| address.network());
        Self::digest("network", &network)
    }

    fn digest(kind: &str, value: &str) -> Self {
        let digest = URL_SAFE_NO_PAD.encode(Sha256::digest(value));
        Self(format!("{kind}:{}", &digest[..DIGEST_LENGTH]))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::net::IpAddr;

    use axum::http::Request;
    use ever_pinler_core::id::{AssistantRunId, PersonId};
    use ever_pinler_core::principal::{Person, Role, Workspace};
    use ever_pinler_test_utils::{CountedIds, operator_of, two_workspaces};

    use super::*;

    /// Somebody at this address.
    pub(crate) fn at(address: &str) -> Caller {
        Caller::of(&request(address, None))
    }

    fn request(address: &str, caller: Option<Principal>) -> Parts {
        let (mut parts, ()) = Request::new(()).into_parts();
        let address: IpAddr = address.parse().expect("an address");
        parts.extensions.insert(ClientAddress(address));
        if let Some(caller) = caller {
            parts.extensions.insert(caller);
        }
        parts
    }

    fn visitor_of(workspace: &Workspace) -> Principal {
        let person = Person {
            id: PersonId(CountedIds::nth(7)),
            own_workspace: workspace.id,
            role: Role::Owner,
        };
        Principal {
            workspace: workspace.clone(),
            caller: ever_pinler_core::principal::Caller::Visitor {
                person,
                expires_at: None,
            },
        }
    }

    /// An assistant that works for whoever this caller is.
    fn assistant_of(caller: &Principal) -> Principal {
        let works_for = match caller.person().cloned() {
            Some(person) => WorksFor::Visitor(person),
            None => WorksFor::LocalOwner,
        };
        Principal {
            workspace: caller.workspace.clone(),
            caller: ever_pinler_core::principal::Caller::Assistant {
                assistant: None,
                run: AssistantRunId(CountedIds::nth(8)),
                works_for,
            },
        }
    }

    #[test]
    fn an_assistant_counts_as_whom_it_works_for() {
        let [first, _] = two_workspaces();
        let here = "198.51.100.7";
        for caller in [visitor_of(&first), operator_of(&first)] {
            let assistant = Caller::of(&request(here, Some(assistant_of(&caller))));
            assert_eq!(assistant, Caller::of(&request(here, Some(caller))));
        }
    }

    #[test]
    fn a_visitor_counts_as_a_network_and_a_workspace_as_itself() {
        let [first, second] = two_workspaces();
        let (here, there) = ("198.51.100.7", "203.0.113.9");
        let of = |address: &str, caller: Principal| Caller::of(&request(address, Some(caller)));
        assert_eq!(
            of(here, operator_of(&first)),
            of(there, operator_of(&first))
        );
        assert_ne!(
            of(here, operator_of(&first)),
            of(here, operator_of(&second))
        );
        assert_ne!(of(here, operator_of(&first)), at(here));
        assert_eq!(of(here, visitor_of(&first)), at(here));
        assert_ne!(at(here), at(there));
    }

    #[test]
    fn a_whole_64_of_version_6_is_one_network() {
        assert_eq!(at("2001:db8:1:2::1"), at("2001:db8:1:2:ffff::9"));
        assert_ne!(at("2001:db8:1:2::1"), at("2001:db8:1:3::1"));
    }

    #[test]
    fn only_a_digest_is_kept() {
        let Caller(kept) = at("198.51.100.7");
        assert_eq!(kept.len(), "network:".len() + DIGEST_LENGTH);
        assert!(!kept.contains("198"), "{kept}");
    }
}
