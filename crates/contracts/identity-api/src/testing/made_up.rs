// SPDX-License-Identifier: Apache-2.0
//! People who do not exist.

use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_test_utils::{CountedIds, TEST_NOW};
use time::Duration;
use uuid::Uuid;

use crate::{PersonCard, PersonKind};

/// A person with an account, a proven address and a personal workspace. `count` tells people apart.
#[must_use]
pub fn person(count: u32) -> PersonCard {
    let id = PersonId(CountedIds::nth(0xAC_0000 + u64::from(count)));
    PersonCard {
        id,
        name: format!("Person {count}"),
        email: Some(format!("person{count}@example.com")),
        kind: PersonKind::Account { email_proven: true },
        own_workspace: workspace_of(id, WorkspaceKind::Personal),
    }
}

/// The same person, when the operator bound them to this workspace.
#[must_use]
pub fn person_bound_to(count: u32, workspace: &Workspace) -> PersonCard {
    PersonCard {
        own_workspace: workspace.clone(),
        ..person(count)
    }
}

/// A visitor whose workspace ends in a week. `count` tells visitors apart.
#[must_use]
pub fn visitor(count: u32) -> PersonCard {
    let id = PersonId(CountedIds::nth(0xF1_0000 + u64::from(count)));
    PersonCard {
        id,
        name: "Visitor".to_owned(),
        email: None,
        kind: PersonKind::Visitor {
            ends_at: TEST_NOW + Duration::WEEK,
        },
        own_workspace: workspace_of(id, WorkspaceKind::Visitor),
    }
}

/// A workspace that came with its person, named after them and with an id of its own.
fn workspace_of(person: PersonId, kind: WorkspaceKind) -> Workspace {
    let id = person.uuid().as_u128() + 0x1_0000_0000;
    Workspace {
        id: WorkspaceId(Uuid::from_u128(id)),
        name: WorkspaceName::parse(format!("user:{person}")).expect("a name"),
        kind,
    }
}
