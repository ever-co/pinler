// SPDX-License-Identifier: Apache-2.0
//! Who may say yes.

use ever_pinler_core::id::{KeyId, PersonId};
use ever_pinler_core::name::PermissionName;
use ever_pinler_core::principal::{Caller, Principal};
use ever_pinler_core::problem::Problem;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::refusals::{needs_person, permissions_missing};

/// Who said yes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Approver {
    /// A person, with an account or without one.
    Person(PersonId),
    /// The one owner of an installation that runs for a single person.
    LocalOwner,
    /// Whoever opened a page of the app with the key of the operator.
    OperatorKey,
    /// Whoever plays a role of the public demo.
    Demo {
        /// The role.
        role: String,
    },
    /// A key an owner gave the right.
    Key {
        /// The key.
        key: KeyId,
        /// The owner.
        allowed_by: PersonId,
    },
}

/// A key an owner allowed to approve, as the row of the key says it. The method `approves-for` of
/// `workspaces.integration-keys@1` answers the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyThatApproves {
    /// The key.
    pub key: KeyId,
    /// The owner who allowed it.
    pub allowed_by: PersonId,
}

/// What a yes needs of whoever says it.
pub struct ApprovalAsked<'a> {
    /// The permissions, one for each kind of thing the yes stands for. Somebody who holds only some of them says yes to
    /// nothing, because one yes is for all of it.
    pub permissions: &'a [PermissionName],
    /// Whether the role of this person holds a permission in this project. The host answers it, so that a role which
    /// counts only in some projects is decided in one place.
    pub is_held: &'a (dyn Fn(&PermissionName) -> bool + Sync),
    /// Whether the request comes from a page of the app and from no tool, as `InPerson` of `auth` says it. Whoever opened
    /// the page with the key of the operator is a person, and a program with this key is none.
    pub at_a_page: bool,
    /// What the row of the key of this request says, when the request came with one that may approve. None where a key
    /// never does, as for a text the public reads.
    pub key: Option<&'a KeyThatApproves>,
    /// The page where a person says yes.
    pub approve_at: &'a str,
}

impl Approver {
    /// The person behind a request, or none for a program and for a public link. Every place that keeps a yes for people
    /// asks this one function, so that they never differ.
    ///
    /// A session is a person, also where a tool of the chat runs with it, because the chat waits for their yes first. So
    /// is a visitor without an account or a role of the demo: what those may not do says the access rule of the operation.
    /// The key of the operator is a person only `at_a_page`. An assistant is never one, whomever it works for.
    #[must_use]
    pub fn in_person(caller: &Caller, at_a_page: bool) -> Option<Self> {
        match caller {
            Caller::Account(person) | Caller::Visitor { person, .. } => {
                Some(Self::Person(person.id))
            }
            Caller::LocalOwner => Some(Self::LocalOwner),
            Caller::DemoRole { id } => Some(Self::Demo { role: id.clone() }),
            Caller::OperatorKey => at_a_page.then_some(Self::OperatorKey),
            Caller::IntegrationKey { .. }
            | Caller::PublicLink { .. }
            | Caller::Assistant { .. } => None,
        }
    }

    /// Who says yes with this request.
    ///
    /// Refused with [`needs_person`] for a program without the right and for a public link, and with
    /// [`permissions_missing`] for a person who may not say yes to all of it. A key has no role: the owner who allowed it
    /// answers for it.
    pub fn of(principal: &Principal, asked: &ApprovalAsked<'_>) -> Result<Self, Problem> {
        if let Some(key) = asked.key_of(&principal.caller) {
            return Ok(key);
        }
        let person = Self::in_person(&principal.caller, asked.at_a_page);
        let person = person.ok_or_else(|| needs_person(asked.approve_at))?;
        if matches!(person, Self::Person(_)) {
            asked.all_held()?;
        }
        Ok(person)
    }
}

impl ApprovalAsked<'_> {
    /// The key of this caller, when it is the one that may approve.
    fn key_of(&self, caller: &Caller) -> Option<Approver> {
        let Caller::IntegrationKey { id, .. } = caller else {
            return None;
        };
        let right = self.key.filter(|right| right.key == *id)?;
        Some(Approver::Key {
            key: right.key,
            allowed_by: right.allowed_by,
        })
    }

    fn all_held(&self) -> Result<(), Problem> {
        let is_missing = |name: &&PermissionName| !(self.is_held)(name);
        let missing: Vec<&PermissionName> = self.permissions.iter().filter(is_missing).collect();
        if missing.is_empty() {
            return Ok(());
        }
        Err(permissions_missing(&missing))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ever_pinler_core::id::{AssistantRunId, WorkspaceId};
    use ever_pinler_core::name::{LinkKind, WorkspaceName};
    use ever_pinler_core::principal::{Person, Role, WorksFor, Workspace, WorkspaceKind};
    use uuid::Uuid;

    use super::*;

    const PAGE: &str = "https://pinler.example.com/acme/boats/emails/7";
    const MIRA: PersonId = PersonId(Uuid::from_u128(1));
    const KEY: KeyId = KeyId(Uuid::from_u128(2));

    const EMAILS: PermissionName = PermissionName::from_static("emails.approve");
    const CAMPAIGNS: PermissionName = PermissionName::from_static("campaigns.approve");

    fn asked_by(caller: Caller, key: Option<&KeyThatApproves>) -> Result<Approver, Problem> {
        with_permissions(caller, key, &[EMAILS, CAMPAIGNS])
    }

    fn with_permissions(
        caller: Caller,
        key: Option<&KeyThatApproves>,
        held: &[PermissionName],
    ) -> Result<Approver, Problem> {
        let workspace = Workspace {
            id: WorkspaceId(Uuid::from_u128(3)),
            name: WorkspaceName::from_static("acme"),
            kind: WorkspaceKind::Team,
        };
        let asked = ApprovalAsked {
            permissions: &[EMAILS, CAMPAIGNS],
            is_held: &|name| held.contains(name),
            at_a_page: false,
            key,
            approve_at: PAGE,
        };
        Approver::of(&Principal { workspace, caller }, &asked)
    }

    fn mira() -> Person {
        Person {
            id: MIRA,
            own_workspace: WorkspaceId(Uuid::from_u128(4)),
            role: Role::Editor,
        }
    }

    fn by_key() -> Caller {
        Caller::IntegrationKey {
            id: KEY,
            scopes: BTreeSet::new(),
        }
    }

    #[test]
    fn a_person_and_a_key_with_the_right_say_yes() {
        let person = asked_by(Caller::Account(mira()), None);
        assert_eq!(person, Ok(Approver::Person(MIRA)));
        assert_eq!(asked_by(Caller::LocalOwner, None), Ok(Approver::LocalOwner));
        let right = KeyThatApproves {
            key: KEY,
            allowed_by: MIRA,
        };
        let expected = Approver::Key {
            key: KEY,
            allowed_by: MIRA,
        };
        assert_eq!(asked_by(by_key(), Some(&right)), Ok(expected));
    }

    #[test]
    fn everybody_who_sits_there_is_a_person_and_no_program_is() {
        let person = Some(Approver::Person(MIRA));
        let visitor = Caller::Visitor {
            person: mira(),
            expires_at: None,
        };
        let demo = Caller::DemoRole {
            id: "founder".to_owned(),
        };
        let role = "founder".to_owned();
        let link = Caller::PublicLink {
            kind: LinkKind::from_static("report"),
            record: Uuid::nil(),
        };
        let assistant = Caller::Assistant {
            assistant: None,
            run: AssistantRunId(Uuid::from_u128(5)),
            works_for: WorksFor::Account(mira()),
        };
        let operator = Some(Approver::OperatorKey);
        let callers = [
            (Caller::Account(mira()), person.clone(), person.clone()),
            (visitor, person.clone(), person),
            (
                Caller::LocalOwner,
                Some(Approver::LocalOwner),
                Some(Approver::LocalOwner),
            ),
            (
                demo,
                Some(Approver::Demo { role: role.clone() }),
                Some(Approver::Demo { role }),
            ),
            (Caller::OperatorKey, None, operator),
            (by_key(), None, None),
            (link, None, None),
            (assistant, None, None),
        ];
        for (caller, elsewhere, at_a_page) in callers {
            assert_eq!(Approver::in_person(&caller, false), elsewhere, "{caller:?}");
            assert_eq!(Approver::in_person(&caller, true), at_a_page, "{caller:?}");
        }
    }

    #[test]
    fn a_program_opens_the_page() {
        let other = KeyThatApproves {
            key: KeyId(Uuid::from_u128(9)),
            allowed_by: MIRA,
        };
        let link = Caller::PublicLink {
            kind: LinkKind::from_static("report"),
            record: Uuid::nil(),
        };
        let run_of = |works_for| Caller::Assistant {
            assistant: None,
            run: AssistantRunId(Uuid::from_u128(5)),
            works_for,
        };
        let right = KeyThatApproves {
            key: KEY,
            allowed_by: MIRA,
        };
        let refused = [
            (run_of(WorksFor::Account(mira())), None),
            (run_of(WorksFor::LocalOwner), Some(&right)),
            (by_key(), None),
            (by_key(), Some(&other)),
            (link, None),
            (Caller::OperatorKey, None),
        ];
        for (caller, key) in refused {
            assert_eq!(
                asked_by(caller.clone(), key),
                Err(needs_person(PAGE)),
                "{caller:?}"
            );
        }
    }

    #[test]
    fn a_person_who_may_approve_only_a_part_approves_nothing() {
        let mira_with =
            |held: &[PermissionName]| with_permissions(Caller::Account(mira()), None, held);
        assert_eq!(
            mira_with(&[EMAILS]),
            Err(permissions_missing(&[&CAMPAIGNS]))
        );
        let visitor = Caller::Visitor {
            person: mira(),
            expires_at: None,
        };
        let refused = with_permissions(visitor, None, &[EMAILS]);
        assert_eq!(refused, Err(permissions_missing(&[&CAMPAIGNS])));
        let nothing = mira_with(&[]).expect_err("a refusal");
        let names = serde_json::json!(["emails.approve", "campaigns.approve"]);
        assert_eq!(nothing.more["missing"], names);
        let owner = with_permissions(Caller::LocalOwner, None, &[]);
        assert_eq!(owner, Ok(Approver::LocalOwner));
        let right = KeyThatApproves {
            key: KEY,
            allowed_by: MIRA,
        };
        assert!(with_permissions(by_key(), Some(&right), &[]).is_ok());
    }
}
