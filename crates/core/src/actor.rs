// SPDX-License-Identifier: Apache-2.0
//! Who acts, as the input of a service says it.
//!
//! A [`Call`](crate::contract::Call) holds the workspace and no person, so every input that changes something names its
//! [`Actor`]. A route makes one from the caller of its request, a job without a person names its module.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::contract::{Answer, CallError};
use crate::id::{AssistantId, AssistantRunId, KeyId, PersonId};
use crate::name::ModuleId;
use crate::principal::{Caller, Principal};

/// The code of the error for work that needs somebody and was asked for by a module on its own.
pub const NOBODY_ACTS: &str = "nobody_acts";

/// Who changes something.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Actor {
    /// A person, with an account or without one.
    Person(PersonId),
    /// The one owner of an installation without accounts.
    LocalOwner,
    /// A key a person made for another program.
    Key {
        /// The key.
        key: KeyId,
        /// Who made it. The credential of a request does not say it, so whoever looked the key up adds it with
        /// [`Actor::made_by`]. Without it the module `workspaces` knows it by the key.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        made_by: Option<PersonId>,
    },
    /// A key the operator set in the environment, for programs of whoever runs the installation.
    OperatorKey,
    /// A module that acts by itself: a job, a task, a consumer of an event.
    Module(ModuleId),
    /// A run in which a model works while nobody sits there. It is never somebody in person, whomever it works for.
    Assistant {
        /// The assistant. Absent for a run without one, such as a step of an automation.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        assistant: Option<AssistantId>,
        /// The run.
        run: AssistantRunId,
        /// Whom it works for. Absent for the one owner of an installation without accounts.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        works_for: Option<PersonId>,
    },
}

impl Actor {
    /// Who acts in this request. Nobody does through a role of the public demo or through a link that opens one record.
    #[must_use]
    pub fn of(principal: &Principal) -> Option<Self> {
        match &principal.caller {
            Caller::LocalOwner => Some(Self::LocalOwner),
            Caller::Account(person) | Caller::Visitor { person, .. } => {
                Some(Self::Person(person.id))
            }
            Caller::OperatorKey => Some(Self::OperatorKey),
            Caller::IntegrationKey { id, .. } => Some(Self::Key {
                key: *id,
                made_by: None,
            }),
            Caller::Assistant {
                assistant,
                run,
                works_for,
            } => Some(Self::Assistant {
                assistant: *assistant,
                run: *run,
                works_for: works_for.person().map(|person| person.id),
            }),
            Caller::DemoRole { .. } | Caller::PublicLink { .. } => None,
        }
    }

    /// The same actor with the person who made its key. Nobody but a key has such a person.
    #[must_use]
    pub fn made_by(self, person: PersonId) -> Self {
        match self {
            Self::Key { key, .. } => Self::Key {
                key,
                made_by: Some(person),
            },
            other => other,
        }
    }

    /// The person who acts, or who made the key that does. An assistant names nobody here: what it did was not done by
    /// the person it works for.
    #[must_use]
    pub const fn person(&self) -> Option<PersonId> {
        match self {
            Self::Person(person) => Some(*person),
            Self::Key { made_by, .. } => *made_by,
            Self::LocalOwner | Self::OperatorKey | Self::Module(_) | Self::Assistant { .. } => None,
        }
    }

    /// Whether a person acts themselves, and no program for them.
    #[must_use]
    pub const fn is_in_person(&self) -> bool {
        matches!(self, Self::Person(_) | Self::LocalOwner)
    }

    /// Refuses a module on its own, for an operation that needs a person, or a key or an assistant that works for one.
    /// Whoever fills such an operation asks this first.
    pub fn needs_somebody(&self) -> Answer<()> {
        let Self::Module(module) = self else {
            return Ok(());
        };
        let log = format!("{module} asked on its own for something only somebody does");
        Err(CallError::permanent(NOBODY_ACTS, log))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::json;
    use uuid::Uuid;

    use super::*;
    use crate::contract::Failure;
    use crate::id::WorkspaceId;
    use crate::name::{LinkKind, WorkspaceName};
    use crate::principal::{Person, Role, WorksFor, Workspace, WorkspaceKind};

    const PERSON: PersonId = PersonId(Uuid::from_u128(1));
    const KEY: KeyId = KeyId(Uuid::from_u128(2));
    const ASSISTANT: AssistantId = AssistantId(Uuid::from_u128(3));
    const RUN: AssistantRunId = AssistantRunId(Uuid::from_u128(4));

    const fn at_work(assistant: Option<AssistantId>, works_for: Option<PersonId>) -> Actor {
        Actor::Assistant {
            assistant,
            run: RUN,
            works_for,
        }
    }

    fn actor(caller: Caller) -> Option<Actor> {
        let workspace = Workspace {
            id: WorkspaceId(Uuid::nil()),
            name: WorkspaceName::from_static("acme"),
            kind: WorkspaceKind::Team,
        };
        Actor::of(&Principal { workspace, caller })
    }

    #[test]
    fn every_caller_who_can_be_named_acts() {
        let person = Person {
            id: PERSON,
            own_workspace: WorkspaceId(Uuid::nil()),
            role: Role::Viewer,
        };
        let visitor = Caller::Visitor {
            person: person.clone(),
            expires_at: None,
        };
        let key = Caller::IntegrationKey {
            id: KEY,
            scopes: BTreeSet::new(),
        };
        let demo = Caller::DemoRole {
            id: "founder".to_owned(),
        };
        let link = Caller::PublicLink {
            kind: LinkKind::from_static("report"),
            record: Uuid::nil(),
        };
        let by_key = Actor::Key {
            key: KEY,
            made_by: None,
        };
        let run = |assistant, works_for| Caller::Assistant {
            assistant,
            run: RUN,
            works_for,
        };
        let table = [
            (
                run(Some(ASSISTANT), WorksFor::Account(person.clone())),
                Some(at_work(Some(ASSISTANT), Some(PERSON))),
            ),
            (
                run(None, WorksFor::Visitor(person.clone())),
                Some(at_work(None, Some(PERSON))),
            ),
            (run(None, WorksFor::LocalOwner), Some(at_work(None, None))),
            (Caller::LocalOwner, Some(Actor::LocalOwner)),
            (Caller::Account(person), Some(Actor::Person(PERSON))),
            (visitor, Some(Actor::Person(PERSON))),
            (Caller::OperatorKey, Some(Actor::OperatorKey)),
            (key, Some(by_key)),
            (demo, None),
            (link, None),
        ];
        for (caller, expected) in table {
            assert_eq!(actor(caller.clone()), expected, "{caller:?}");
        }
    }

    /// One actor of every kind, with its JSON and whether it acts in person.
    fn stored() -> [(Actor, serde_json::Value, bool); 8] {
        let key = Actor::Key {
            key: KEY,
            made_by: None,
        };
        let (person, by) = (PERSON.to_string(), KEY.to_string());
        let (assistant, run) = (ASSISTANT.to_string(), RUN.to_string());
        [
            (Actor::Person(PERSON), json!({ "person": person }), true),
            (Actor::LocalOwner, json!("local-owner"), true),
            (key.clone(), json!({ "key": { "key": by } }), false),
            (
                key.made_by(PERSON),
                json!({ "key": { "key": by, "made_by": person } }),
                false,
            ),
            (Actor::OperatorKey, json!("operator-key"), false),
            (
                Actor::Module(ModuleId::from_static("people")),
                json!({ "module": "people" }),
                false,
            ),
            (
                at_work(Some(ASSISTANT), Some(PERSON)),
                json!({ "assistant": { "assistant": assistant, "run": run, "works_for": person } }),
                false,
            ),
            (
                at_work(None, None),
                json!({ "assistant": { "run": run } }),
                false,
            ),
        ]
    }

    #[test]
    fn the_json_of_an_actor_stays_the_stored_one() {
        for (actor, json, in_person) in stored() {
            assert_eq!(serde_json::to_value(&actor).expect("JSON"), json);
            let back: Actor = serde_json::from_value(json).expect("an actor");
            assert_eq!(back, actor);
            assert_eq!(back.is_in_person(), in_person, "{actor:?}");
        }
    }

    #[test]
    fn the_person_behind_a_key_is_the_one_who_made_it() {
        let people = stored().map(|(actor, ..)| actor.person());
        let maker = Some(PERSON);
        assert_eq!(people, [maker, None, None, maker, None, None, None, None]);
        assert_eq!(Actor::LocalOwner.made_by(PERSON), Actor::LocalOwner);
    }

    #[test]
    fn a_module_on_its_own_is_nobody() {
        for (actor, ..) in stored() {
            let answer = actor.needs_somebody();
            if !matches!(actor, Actor::Module(_)) {
                assert_eq!(answer, Ok(()));
                continue;
            }
            let refused = answer.expect_err("nobody acts");
            assert_eq!(
                (refused.kind, &*refused.code),
                (Failure::Permanent, NOBODY_ACTS)
            );
        }
    }
}
