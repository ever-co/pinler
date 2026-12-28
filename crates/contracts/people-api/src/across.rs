// SPDX-License-Identifier: Apache-2.0
//! The service `people.contacts.across@1`: the people of all projects of a workspace, for its owners.
//!
//! Everything else in this crate answers for one project, and never says that another one knows somebody.

use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::ScopeName;
use ever_pinler_core::principal::{Caller, Principal, Role};
use ever_pinler_core::problem::Problem;
use ever_pinler_mail_api::Address;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::check::Wrong;
use crate::contacts::MAX_IDS;
use crate::erased::Erased;
use crate::refusals::only_an_owner_sees;

/// The scope a key needs to erase somebody.
pub const ERASE_SCOPE: ScopeName = ScopeName::from_static("people.erase");

/// The longest name of whoever asked for an erase, in characters.
pub const ASKED_BY_LENGTH: usize = 200;

/// Somebody who sees the people of all projects: an owner, in person. Only a request of one makes it:
///
/// ```compile_fail,E0451
/// # use ever_pinler_core::actor::Actor;
/// # use ever_pinler_people_api::SeesAll;
/// SeesAll { actor: Actor::LocalOwner };
/// ```
///
/// It can be read back from JSON, so it guards against mistakes and is no lock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SeesAll {
    actor: Actor,
}

/// Somebody who may erase a person: an owner, or a key with the scope [`ERASE_SCOPE`]. Only a request of one makes it:
///
/// ```compile_fail,E0451
/// # use ever_pinler_core::actor::Actor;
/// # use ever_pinler_people_api::MayErase;
/// MayErase { actor: Actor::LocalOwner };
/// ```
///
/// It can be read back from JSON, so it guards against mistakes and is no lock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MayErase {
    actor: Actor,
}

fn owner(principal: &Principal) -> Option<Actor> {
    match &principal.caller {
        Caller::LocalOwner => Some(Actor::LocalOwner),
        Caller::Account(person) if person.role == Role::Owner => Some(Actor::Person(person.id)),
        _ => None,
    }
}

impl SeesAll {
    /// Who asks, when that is an owner with an account. Everybody else is refused, a key too.
    pub fn of(principal: &Principal) -> Result<Self, Problem> {
        let actor = owner(principal).ok_or_else(only_an_owner_sees)?;
        Ok(Self { actor })
    }

    /// The same as an actor, for the history.
    #[must_use]
    pub const fn actor(&self) -> &Actor {
        &self.actor
    }
}

impl MayErase {
    /// Who asks, when that is an owner with an account or a key with the right.
    pub fn of(principal: &Principal) -> Result<Self, Problem> {
        let scopes = principal.scopes();
        let is_key = scopes.is_some_and(|scopes| scopes.contains(&ERASE_SCOPE));
        let key = is_key.then(|| Actor::of(principal)).flatten();
        let actor = owner(principal).or(key).ok_or_else(only_an_owner_sees)?;
        Ok(Self { actor })
    }

    /// The same as an actor, for the history.
    #[must_use]
    pub const fn actor(&self) -> &Actor {
        &self.actor
    }
}

/// The question who is known anywhere in the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ListAcross {
    /// Who asks.
    pub by: SeesAll,
    /// An address in any spelling, one from before as well, and nothing else. An empty text finds everybody.
    #[serde(default)]
    pub search: String,
    /// The last person of the page before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<ContactId>,
    /// How many lines, at most [`MAX_IDS`].
    pub limit: u32,
}

/// What one project calls a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KnownIn {
    /// The project.
    pub project: ProjectId,
    /// Their name there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Their address there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<Address>,
}

/// One person, with every project that knows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PersonAcross {
    /// The person.
    pub contact: ContactId,
    /// Where they are known.
    pub known_in: Vec<KnownIn>,
}

/// Somebody who is to be forgotten.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct EraseContact {
    /// The person.
    pub contact: ContactId,
    /// Only in this project. Without one they are gone everywhere in the workspace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectId>,
    /// Who does it.
    pub by: MayErase,
    /// Who asked for it, in words, such as "Ines, by mail". At most [`ASKED_BY_LENGTH`] characters. It outlives the erase as
    /// the proof that somebody asked, so it never stands in an event, a log, an error or a job, and the page says that no
    /// name is needed.
    pub asked_by: String,
    /// When they asked.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub asked_at: OffsetDateTime,
}

impl ListAcross {
    /// Refuses a page of none or of more than [`MAX_IDS`]. Whoever implements [`ContactsAcross`] asks this first.
    pub fn check(&self) -> Answer<()> {
        let limit = usize::try_from(self.limit).unwrap_or(usize::MAX);
        if (1..=MAX_IDS).contains(&limit) {
            return Ok(());
        }
        let log = format!("a page of {limit} people, and 1 to {MAX_IDS} are given");
        Err(CallError::permanent("wrong_limit", log))
    }
}

impl EraseContact {
    /// Says what is wrong with the words about who asked. Whoever implements [`ContactsAcross`] asks this first.
    pub fn check(&self) -> Result<(), Problem> {
        let mut wrong = Wrong::default();
        if self.asked_by.trim().is_empty() {
            wrong.add("asked_by", "must say who asked for it");
        }
        wrong.length("asked_by", &self.asked_by, ASKED_BY_LENGTH);
        wrong.or(())
    }
}

contract! {
    /// The people of all projects. Only an owner reaches it.
    pub trait ContactsAcross = "people.contacts.across" @ 1, Service {
        /// One line for each person, with the projects that know them, by their id. Somebody whom two projects know under two
        /// ids has a line for each.
        fn list(ListAcross) -> Vec<PersonAcross> as "list", resend Safe;
        /// Forgets somebody, in one project or everywhere, through the data plan of every module of the build: what a part
        /// knows goes too when the part is switched off. Everywhere means all their ids and addresses, those that only one
        /// project knows too: from each id it goes on to the others of that person until no new one comes. Whoever is gone
        /// already stays gone. It answers which companies went as well, and which companies and notes may still carry the name,
        /// those of the project alone when one is named.
        fn erase(in transaction, EraseContact) -> Result<Erased, Problem> as "erase", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ever_pinler_core::contract::{Contract, Resend};
    use ever_pinler_core::id::{AssistantRunId, KeyId, PersonId, WorkspaceId};
    use ever_pinler_core::name::WorkspaceName;
    use ever_pinler_core::principal::{Person, WorksFor, Workspace, WorkspaceKind};
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;

    const MIRA: PersonId = PersonId(Uuid::from_u128(1));
    const KEY: KeyId = KeyId(Uuid::from_u128(2));

    fn asking(caller: Caller) -> Principal {
        let workspace = Workspace {
            id: WorkspaceId(Uuid::from_u128(3)),
            name: WorkspaceName::from_static("acme"),
            kind: WorkspaceKind::Team,
        };
        Principal { workspace, caller }
    }

    fn account(role: Role) -> Caller {
        Caller::Account(Person {
            id: MIRA,
            own_workspace: WorkspaceId(Uuid::from_u128(4)),
            role,
        })
    }

    fn key(scopes: &[ScopeName]) -> Caller {
        Caller::IntegrationKey {
            id: KEY,
            scopes: scopes.iter().cloned().collect::<BTreeSet<_>>(),
        }
    }

    fn by_owner() -> Principal {
        asking(Caller::LocalOwner)
    }

    #[test]
    fn every_method_says_whether_it_is_asked_again() {
        let operations = <dyn ContactsAcross as Contract>::operations();
        let marks: Vec<(&str, Resend, bool)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend, one.in_transaction))
            .collect();
        let expected = [("list", Resend::Safe, false), ("erase", Resend::Safe, true)];
        assert_eq!(marks, expected);
        let name = <dyn ContactsAcross as Contract>::CONTRACT.to_string();
        assert_eq!(name, "people.contacts.across@1");
    }

    #[test]
    fn only_an_owner_sees_the_people_of_all_projects() {
        for caller in [Caller::LocalOwner, account(Role::Owner)] {
            let principal = asking(caller);
            let sees = SeesAll::of(&principal).expect("an owner");
            let erases = MayErase::of(&principal).expect("an owner");
            assert_eq!(sees.actor(), erases.actor());
        }
        let others = [
            account(Role::Editor),
            account(Role::Viewer),
            Caller::OperatorKey,
            key(&[ScopeName::from_static("people.read")]),
            Caller::Assistant {
                assistant: None,
                run: AssistantRunId(Uuid::from_u128(6)),
                works_for: WorksFor::LocalOwner,
            },
        ];
        for caller in others {
            let principal = asking(caller);
            assert_eq!(SeesAll::of(&principal), Err(only_an_owner_sees()));
            assert_eq!(MayErase::of(&principal), Err(only_an_owner_sees()));
        }
    }

    #[test]
    fn a_key_that_may_erase_sees_nobody() {
        let principal = asking(key(&[ERASE_SCOPE]));
        assert_eq!(SeesAll::of(&principal), Err(only_an_owner_sees()));
        let erases = MayErase::of(&principal).expect("a key with the right");
        let expected = Actor::Key {
            key: KEY,
            made_by: None,
        };
        assert_eq!(erases.actor(), &expected);
    }

    #[test]
    fn an_erase_says_who_asked_for_it() {
        let erase = |asked_by: &str| EraseContact {
            contact: ContactId(Uuid::from_u128(5)),
            project: None,
            by: MayErase::of(&by_owner()).expect("an owner"),
            asked_by: asked_by.to_owned(),
            asked_at: datetime!(2026-12-01 09:00 UTC),
        };
        assert_eq!(erase("Ines, by mail").check(), Ok(()));
        for wrong in ["  ", &"i".repeat(ASKED_BY_LENGTH + 1)] {
            let refused = erase(wrong).check().expect_err("a refusal");
            assert_eq!(refused.errors[0].path, "asked_by");
        }
    }

    #[test]
    fn a_page_has_a_size() {
        let page = |limit: u32| ListAcross {
            by: SeesAll::of(&by_owner()).expect("an owner"),
            search: String::new(),
            after: None,
            limit,
        };
        let is_taken = [0, 1, 100, 101].map(|limit| page(limit).check().is_ok());
        assert_eq!(is_taken, [false, true, true, false]);
    }
}
