// SPDX-License-Identifier: Apache-2.0
//! An owner who acts in person.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::principal::{Caller, Principal, Role};
use ever_pinler_core::problem::Problem;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::refusals::only_an_owner_lifts;

/// An owner of the workspace who acts in person. Only a request of one makes it:
///
/// ```compile_fail,E0451
/// # use ever_pinler_core::actor::Actor;
/// # use ever_pinler_delivery_api::OwnerInPerson;
/// OwnerInPerson { actor: Actor::LocalOwner };
/// ```
///
/// It can be read back from JSON, so it guards against mistakes and is no lock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OwnerInPerson {
    actor: Actor,
}

impl OwnerInPerson {
    /// Who asks, when that is an owner with an account. An editor, a visitor, a key, an assistant and the demo are
    /// refused.
    pub fn of(principal: &Principal) -> Result<Self, Problem> {
        let actor = match &principal.caller {
            Caller::LocalOwner => Actor::LocalOwner,
            Caller::Account(person) if person.role == Role::Owner => Actor::Person(person.id),
            _ => return Err(only_an_owner_lifts()),
        };
        Ok(Self { actor })
    }

    /// The same as an actor, for the history.
    #[must_use]
    pub const fn actor(&self) -> &Actor {
        &self.actor
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ever_pinler_core::id::{AssistantRunId, KeyId, PersonId, WorkspaceId};
    use ever_pinler_core::name::{LinkKind, WorkspaceName};
    use ever_pinler_core::principal::{Person, WorksFor, Workspace, WorkspaceKind};
    use uuid::Uuid;

    use super::*;

    fn asked_by(caller: Caller) -> Result<Actor, Problem> {
        let workspace = Workspace {
            id: WorkspaceId(Uuid::nil()),
            name: WorkspaceName::from_static("acme"),
            kind: WorkspaceKind::Team,
        };
        let owner = OwnerInPerson::of(&Principal { workspace, caller })?;
        Ok(owner.actor().clone())
    }

    fn person(role: Role) -> Person {
        Person {
            id: PersonId(Uuid::from_u128(1)),
            own_workspace: WorkspaceId(Uuid::nil()),
            role,
        }
    }

    #[test]
    fn only_an_owner_with_an_account_is_one() {
        let owner = Caller::Account(person(Role::Owner));
        let mira = Actor::Person(PersonId(Uuid::from_u128(1)));
        assert_eq!(asked_by(owner), Ok(mira));
        assert_eq!(asked_by(Caller::LocalOwner), Ok(Actor::LocalOwner));
        let run_of = |works_for| Caller::Assistant {
            assistant: None,
            run: AssistantRunId(Uuid::nil()),
            works_for,
        };
        let others = [
            run_of(WorksFor::LocalOwner),
            run_of(WorksFor::Account(person(Role::Owner))),
            Caller::Account(person(Role::Editor)),
            Caller::Account(person(Role::Viewer)),
            Caller::Visitor {
                person: person(Role::Owner),
                expires_at: None,
            },
            Caller::OperatorKey,
            Caller::IntegrationKey {
                id: KeyId(Uuid::nil()),
                scopes: BTreeSet::new(),
            },
            Caller::DemoRole {
                id: "founder".to_owned(),
            },
            Caller::PublicLink {
                kind: LinkKind::from_static("draft"),
                record: Uuid::nil(),
            },
        ];
        for caller in others {
            assert_eq!(asked_by(caller), Err(only_an_owner_lifts()));
        }
    }
}
