// SPDX-License-Identifier: Apache-2.0
//! Who changed something: how it is kept, and what a person reads.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::actor::Actor;
use ever_pinler_core::id::PersonId;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_identity_api::{MAX_IDS, People};
use ever_pinler_module_api::ModuleContext;
use serde::Serialize;
use serde_json::Value;
use time::{OffsetDateTime, UtcOffset};
use utoipa::ToSchema;

use crate::items::Moment;

/// What stands in the place of an actor for a role of the public demo, which is nobody.
const DEMO: &str = "demo";

/// Who changes something with this request, and when.
pub(super) fn moment(cx: &ModuleContext, caller: &Principal) -> Moment {
    let actor = Actor::of(caller).and_then(|actor| serde_json::to_value(actor).ok());
    Moment {
        by: actor.unwrap_or_else(|| DEMO.into()),
        at: cx.now(),
    }
}

/// What kind of somebody it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = TemplateChangerKind)]
pub(super) enum ChangerKind {
    /// A person, with an account or without one.
    Person,
    /// Another program, with a key somebody made.
    Program,
    /// An assistant that worked for somebody.
    Assistant,
    /// Pinler itself.
    Pinler,
    /// Somebody who tried the public demo.
    Demo,
}

/// Who changed a text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = TemplateChanger)]
pub(super) struct ChangerView {
    pub(super) kind: ChangerKind,
    /// The person, or whoever made the key of the program. Null for an assistant, when nobody with a name did it, and when
    /// they are gone.
    #[schema(required = true)]
    pub(super) name: Option<String>,
}

/// The names of people, for the actors of some rows.
#[derive(Debug, Default)]
pub(super) struct Names(BTreeMap<PersonId, String>);

impl Names {
    /// Asks for the names of everybody in `kept`. A name that cannot be read is left out: a list without names is better
    /// than no list.
    pub(super) async fn of(cx: &ModuleContext, caller: &Principal, kept: &[&Value]) -> Self {
        let people = kept.iter().filter_map(|value| actor(value)?.person());
        let people: BTreeSet<PersonId> = people.collect();
        let people: Vec<PersonId> = people.into_iter().collect();
        let mut names = BTreeMap::new();
        if people.is_empty() {
            return Self(names);
        }
        let Ok(service) = cx.service::<dyn People>(&TenantScope::of(caller)).await else {
            return Self(names);
        };
        let call = cx.call(&caller.workspace);
        for part in people.chunks(MAX_IDS) {
            if let Ok(found) = service.find(&call, part.to_vec()).await {
                names.extend(found.into_iter().map(|person| (person.id, person.name)));
            }
        }
        Self(names)
    }

    pub(super) fn view(&self, kept: &Value) -> ChangerView {
        let actor = actor(kept);
        let kind = match &actor {
            Some(Actor::Person(_) | Actor::LocalOwner) => ChangerKind::Person,
            Some(Actor::Key { .. } | Actor::OperatorKey) => ChangerKind::Program,
            Some(Actor::Assistant { .. }) => ChangerKind::Assistant,
            Some(Actor::Module(_)) => ChangerKind::Pinler,
            None => ChangerKind::Demo,
        };
        let person = actor.and_then(|actor| actor.person());
        ChangerView {
            kind,
            name: person.and_then(|person| self.0.get(&person).cloned()),
        }
    }

    /// The refusal of a save that began at a state somebody else has changed since.
    pub(super) fn changed_elsewhere(&self, by: &Value, at: OffsetDateTime) -> Problem {
        let who = self.view(by).name;
        let who = who.as_deref().unwrap_or("Somebody");
        let at = at.to_offset(UtcOffset::UTC);
        let (hour, minute) = (at.hour(), at.minute());
        let sentence =
            format!("{who} changed this at {hour:02}:{minute:02} UTC, while you were writing.");
        Problem::conflict("changed_elsewhere", sentence)
    }
}

fn actor(kept: &Value) -> Option<Actor> {
    serde_json::from_value(kept.clone()).ok()
}
