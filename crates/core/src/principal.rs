// SPDX-License-Identifier: Apache-2.0
//! Who is calling, the same for a browser session, a key, an agent tool and the local owner.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::id::{AssistantId, AssistantRunId, KeyId, PersonId, WorkspaceId};
use crate::name::{LinkKind, ScopeName, WorkspaceName};
use crate::problem::Problem;

/// What a person may do in a workspace.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Reads everything, changes nothing.
    Viewer,
    /// Reads and changes the work.
    Editor,
    /// Also manages connections, keys, members and what is switched on.
    Owner,
}

/// What kind of workspace it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum WorkspaceKind {
    /// Named by the operator in the settings of the installation.
    Operator,
    /// Belongs to one person with an account.
    Personal,
    /// Shared by people.
    Team,
    /// Belongs to a visitor who has no account yet.
    Visitor,
    /// Belongs to the public demo.
    Demo,
}

/// The workspace a request works in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Workspace {
    /// Its id, which every row of its data carries.
    pub id: WorkspaceId,
    /// Its name, as people and the workspace header write it.
    pub name: WorkspaceName,
    /// What kind it is.
    pub kind: WorkspaceKind,
}

/// The person behind a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// The person.
    pub id: PersonId,
    /// The workspace that belongs to this person, which may differ from the one the request works in.
    pub own_workspace: WorkspaceId,
    /// The role in the workspace the request works in.
    pub role: Role,
}

/// Whom an assistant works for. It may never do more than they may at this moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorksFor {
    /// The one owner of an installation without accounts.
    LocalOwner,
    /// A person with an account.
    Account(Person),
    /// A person without an account.
    Visitor(Person),
}

impl WorksFor {
    /// The person, when they have an id.
    #[must_use]
    pub const fn person(&self) -> Option<&Person> {
        match self {
            Self::LocalOwner => None,
            Self::Account(person) | Self::Visitor(person) => Some(person),
        }
    }

    /// Their role in the workspace the run works in.
    #[must_use]
    pub fn role(&self) -> Role {
        self.person().map_or(Role::Owner, |person| person.role)
    }
}

/// Who a credential belongs to. A key has no person, and so no role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Caller {
    /// The one owner of an installation that runs for a single person, without accounts.
    LocalOwner,
    /// A person with an account.
    Account(Person),
    /// A person without an account, whose workspace ends unless they sign up.
    Visitor {
        /// The person.
        person: Person,
        /// When the workspace ends.
        expires_at: Option<OffsetDateTime>,
    },
    /// A key the operator set in the environment.
    OperatorKey,
    /// A key a person made for another program.
    IntegrationKey {
        /// The key, for records.
        id: KeyId,
        /// What it may do.
        scopes: BTreeSet<ScopeName>,
    },
    /// One of the roles of the public demo.
    DemoRole {
        /// The id of the role, for example `founder`.
        id: String,
    },
    /// Whoever holds a link that opens one record.
    PublicLink {
        /// What kind of link it is.
        kind: LinkKind,
        /// The record it opens.
        record: Uuid,
    },
    /// A run in which a model works while nobody sits there. No credential of a request stands for one: only the process
    /// itself makes it. It is nobody in person, so it approves nothing and is no member of a workspace.
    Assistant {
        /// The assistant. Absent for a run without one, such as a step of an automation.
        assistant: Option<AssistantId>,
        /// The run.
        run: AssistantRunId,
        /// Whom it works for.
        works_for: WorksFor,
    },
}

/// The kind of a [`Caller`], where the rest does not matter: rate classes, records, metrics.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CallerKind {
    /// See [`Caller::LocalOwner`].
    LocalOwner,
    /// See [`Caller::Account`].
    Account,
    /// See [`Caller::Visitor`].
    Visitor,
    /// See [`Caller::OperatorKey`].
    OperatorKey,
    /// See [`Caller::IntegrationKey`].
    IntegrationKey,
    /// See [`Caller::DemoRole`].
    DemoRole,
    /// See [`Caller::PublicLink`].
    PublicLink,
    /// See [`Caller::Assistant`].
    Assistant,
}

/// A checked credential: who calls, and in which workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Principal {
    /// The workspace the request works in.
    pub workspace: Workspace,
    /// Who calls.
    pub caller: Caller,
}

impl Principal {
    /// The kind of caller.
    #[must_use]
    pub const fn kind(&self) -> CallerKind {
        match self.caller {
            Caller::LocalOwner => CallerKind::LocalOwner,
            Caller::Account(_) => CallerKind::Account,
            Caller::Visitor { .. } => CallerKind::Visitor,
            Caller::OperatorKey => CallerKind::OperatorKey,
            Caller::IntegrationKey { .. } => CallerKind::IntegrationKey,
            Caller::DemoRole { .. } => CallerKind::DemoRole,
            Caller::PublicLink { .. } => CallerKind::PublicLink,
            Caller::Assistant { .. } => CallerKind::Assistant,
        }
    }

    /// The person who calls, when there is one. An assistant is not the person it works for, see
    /// [`works_for`](Self::works_for).
    #[must_use]
    pub const fn person(&self) -> Option<&Person> {
        match &self.caller {
            Caller::Account(person) | Caller::Visitor { person, .. } => Some(person),
            _ => None,
        }
    }

    /// The person, for an operation that makes no sense without one. A caller without a person is refused with this
    /// sentence, which says what to do: "Sign in to manage the members of a workspace."
    pub fn person_or(&self, sentence: &str) -> Result<&Person, Problem> {
        let refusal = || Problem::forbidden("person_required", sentence);
        self.person().ok_or_else(refusal)
    }

    /// What a key of another program may do. Nobody else is limited by scopes.
    #[must_use]
    pub const fn scopes(&self) -> Option<&BTreeSet<ScopeName>> {
        match &self.caller {
            Caller::IntegrationKey { scopes, .. } => Some(scopes),
            _ => None,
        }
    }

    /// When the workspace of a visitor ends. Nobody else has an end.
    #[must_use]
    pub const fn visitor_ends_at(&self) -> Option<OffsetDateTime> {
        match self.caller {
            Caller::Visitor { expires_at, .. } => expires_at,
            _ => None,
        }
    }

    /// The one record a public link opens, with the kind of the link.
    #[must_use]
    pub const fn linked_record(&self) -> Option<(&LinkKind, Uuid)> {
        match &self.caller {
            Caller::PublicLink { kind, record } => Some((kind, *record)),
            _ => None,
        }
    }

    /// Whom an assistant works for. Everybody else acts for themselves.
    #[must_use]
    pub const fn works_for(&self) -> Option<&WorksFor> {
        match &self.caller {
            Caller::Assistant { works_for, .. } => Some(works_for),
            _ => None,
        }
    }

    /// Whether this caller runs the installation: its local owner, or a key the operator set.
    #[must_use]
    pub const fn runs_installation(&self) -> bool {
        matches!(self.caller, Caller::LocalOwner | Caller::OperatorKey)
    }

    /// The role in the workspace. The local owner is an owner, a key has no role, and an assistant has the role of whom it
    /// works for.
    #[must_use]
    pub fn role(&self) -> Option<Role> {
        match &self.caller {
            Caller::LocalOwner => Some(Role::Owner),
            Caller::Assistant { works_for, .. } => Some(works_for.role()),
            _ => self.person().map(|person| person.role),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn principal(caller: Caller) -> Principal {
        Principal {
            workspace: Workspace {
                id: WorkspaceId(Uuid::nil()),
                name: WorkspaceName::from_static("acme"),
                kind: WorkspaceKind::Team,
            },
            caller,
        }
    }

    /// Which parts each kind of caller has beside its workspace.
    const PARTS: [(CallerKind, &str); 8] = [
        (CallerKind::LocalOwner, "role, installation"),
        (CallerKind::Account, "person, role"),
        (CallerKind::Visitor, "person, role, end"),
        (CallerKind::OperatorKey, "installation"),
        (CallerKind::IntegrationKey, "scopes"),
        (CallerKind::DemoRole, ""),
        (CallerKind::PublicLink, "record"),
        (CallerKind::Assistant, "role, works for"),
    ];

    fn parts(principal: &Principal) -> String {
        let parts = [
            ("person", principal.person().is_some()),
            ("role", principal.role().is_some()),
            ("scopes", principal.scopes().is_some()),
            ("end", principal.visitor_ends_at().is_some()),
            ("record", principal.linked_record().is_some()),
            ("installation", principal.runs_installation()),
            ("works for", principal.works_for().is_some()),
        ];
        let there = parts.into_iter().filter(|(_, is_there)| *is_there);
        let names: Vec<&str> = there.map(|(name, _)| name).collect();
        names.join(", ")
    }

    const END: OffsetDateTime = OffsetDateTime::UNIX_EPOCH;

    /// One caller of every kind.
    fn callers() -> [Caller; 8] {
        let person = Person {
            id: PersonId(Uuid::nil()),
            own_workspace: WorkspaceId(Uuid::nil()),
            role: Role::Editor,
        };
        [
            Caller::LocalOwner,
            Caller::Account(person.clone()),
            Caller::Visitor {
                person: person.clone(),
                expires_at: Some(END),
            },
            Caller::OperatorKey,
            Caller::IntegrationKey {
                id: KeyId(Uuid::nil()),
                scopes: BTreeSet::from([ScopeName::from_static("read")]),
            },
            Caller::DemoRole {
                id: "founder".to_owned(),
            },
            Caller::PublicLink {
                kind: LinkKind::from_static("report"),
                record: Uuid::nil(),
            },
            Caller::Assistant {
                assistant: None,
                run: AssistantRunId(Uuid::nil()),
                works_for: WorksFor::Account(person),
            },
        ]
    }

    #[test]
    fn an_assistant_has_the_role_of_whom_it_works_for_and_is_not_them() {
        let person = |role| Person {
            id: PersonId(Uuid::nil()),
            own_workspace: WorkspaceId(Uuid::nil()),
            role,
        };
        for (works_for, role) in [
            (WorksFor::LocalOwner, Role::Owner),
            (WorksFor::Account(person(Role::Viewer)), Role::Viewer),
            (WorksFor::Visitor(person(Role::Owner)), Role::Owner),
        ] {
            let run = principal(Caller::Assistant {
                assistant: Some(AssistantId(Uuid::nil())),
                run: AssistantRunId(Uuid::nil()),
                works_for: works_for.clone(),
            });
            assert_eq!(run.role(), Some(role));
            assert_eq!(run.works_for(), Some(&works_for));
            assert!(run.person().is_none(), "{works_for:?}");
            assert!(!run.runs_installation(), "{works_for:?}");
        }
    }

    #[test]
    fn a_key_has_no_person_and_no_role() {
        let key = principal(Caller::IntegrationKey {
            id: KeyId(Uuid::nil()),
            scopes: BTreeSet::from([ScopeName::from_static("read")]),
        });
        assert_eq!(key.role(), None);
        assert!(key.person().is_none());
        assert!(!key.runs_installation());
    }

    #[test]
    fn the_local_owner_and_an_operator_key_run_the_installation() {
        assert_eq!(principal(Caller::LocalOwner).role(), Some(Role::Owner));
        assert!(principal(Caller::LocalOwner).runs_installation());
        assert!(principal(Caller::OperatorKey).runs_installation());
        assert_eq!(principal(Caller::OperatorKey).role(), None);
    }

    #[test]
    fn each_kind_of_caller_has_its_parts_and_no_other() {
        let found = callers().map(principal);
        let found = found.map(|principal| (principal.kind(), parts(&principal)));
        assert_eq!(found, PARTS.map(|(kind, parts)| (kind, parts.to_owned())));
    }

    #[test]
    fn the_parts_are_the_ones_of_the_credential() {
        let [local, account, visitor, _, key, _, link, _] = callers().map(principal);
        assert_eq!(local.role(), Some(Role::Owner));
        assert_eq!(account.role(), Some(Role::Editor));
        assert_eq!(visitor.visitor_ends_at(), Some(END));
        let read = BTreeSet::from([ScopeName::from_static("read")]);
        assert_eq!(key.scopes(), Some(&read));
        let report = LinkKind::from_static("report");
        assert_eq!(link.linked_record(), Some((&report, Uuid::nil())));
    }

    #[test]
    fn whoever_needs_a_person_refuses_the_others_in_its_own_words() {
        const SENTENCE: &str = "Sign in to manage the members of a workspace.";
        for principal in callers().map(principal) {
            let answer = principal.person_or(SENTENCE);
            if principal.person().is_some() {
                assert_eq!(answer.ok(), principal.person());
                continue;
            }
            let refused = answer.expect_err("nobody there");
            assert_eq!(refused, Problem::forbidden("person_required", SENTENCE));
            assert_eq!(refused.status, 403);
        }
    }
}
