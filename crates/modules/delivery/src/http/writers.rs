// SPDX-License-Identifier: Apache-2.0
//! Who put somebody on the list or took them off, with their name.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::actor::Actor;
use ever_pinler_core::id::PersonId;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::ApiResult;
use ever_pinler_identity_api::{MAX_IDS, People as Members};
use ever_pinler_module_api::ModuleContext;
use serde::Serialize;
use utoipa::ToSchema;

/// What did something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = DeliveryActorKind)]
enum WriterKind {
    /// Somebody of the workspace.
    Person,
    /// Another program, with a key.
    Key,
    /// An assistant that worked for somebody.
    Assistant,
    /// Whoever runs this installation.
    Operator,
    /// Pinler itself.
    Pinler,
}

/// Who did something.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DeliveryActor)]
pub(crate) struct WriterView {
    kind: WriterKind,
    /// The name of the person, or of whoever made the key. Null when it is not known any more, and for an assistant.
    #[schema(required = true)]
    name: Option<String>,
}

const fn kind_of(who: &Actor) -> WriterKind {
    match who {
        Actor::Person(_) => WriterKind::Person,
        Actor::Key { .. } => WriterKind::Key,
        Actor::Assistant { .. } => WriterKind::Assistant,
        Actor::LocalOwner | Actor::OperatorKey => WriterKind::Operator,
        Actor::Module(_) => WriterKind::Pinler,
    }
}

/// The names of whoever did something.
pub(super) struct Writers(BTreeMap<PersonId, String>);

impl Writers {
    pub(super) async fn of(
        cx: &ModuleContext,
        caller: &Principal,
        actors: impl Iterator<Item = &Actor>,
    ) -> ApiResult<Self> {
        let people: BTreeSet<PersonId> = actors.filter_map(Actor::person).collect();
        let people: Vec<PersonId> = people.into_iter().collect();
        let mut names = BTreeMap::new();
        if !people.is_empty() {
            let scope = TenantScope::of(caller);
            let members = cx.service::<dyn Members>(&scope).await?;
            let call = cx.call(&caller.workspace);
            for some in people.chunks(MAX_IDS) {
                let found = members.find(&call, some.to_vec()).await?.into_iter();
                names.extend(found.map(|card| (card.id, card.name)));
            }
        }
        Ok(Self(names))
    }

    pub(super) fn view(&self, who: &Actor) -> WriterView {
        let name = who.person().and_then(|person| self.0.get(&person).cloned());
        WriterView {
            kind: kind_of(who),
            name,
        }
    }
}
