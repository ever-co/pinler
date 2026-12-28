// SPDX-License-Identifier: Apache-2.0
//! People as other modules know them: each with the workspace that belongs to them.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::Workspace;
use ever_pinler_db::{DbErr, Txn, workspaces};
use ever_pinler_identity_api::{PersonCard, PersonKind};
use sea_orm::Condition;
use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use crate::tables::person::{self, Kind};
use crate::tables::visitor_start;

/// The workspaces the operator named as the own one of a person. Such a person has no personal one.
pub(crate) type Bindings = BTreeMap<PersonId, WorkspaceName>;

/// The people with these ids. An id nobody has is left out.
pub(crate) async fn with_ids(
    txn: &Txn,
    bindings: &Bindings,
    ids: &[PersonId],
) -> Result<BTreeMap<PersonId, PersonCard>, DbErr> {
    let ids = ids.iter().map(|id| id.uuid());
    let query = person::Entity::find().filter(person::Column::Id.is_in(ids));
    let people = query.all(txn.conn()).await?;
    cards_of(txn, bindings, people).await
}

/// The people to whom one of these workspaces belongs, ordered by their ids.
pub(crate) async fn owning(
    txn: &Txn,
    bindings: &Bindings,
    asked: &[WorkspaceId],
) -> Result<Vec<PersonCard>, DbErr> {
    let named = workspaces::by_ids(txn, asked.iter().copied()).await?;
    let is_asked = |name: &WorkspaceName| named.iter().any(|one| &one.name == name);
    let bound = bindings.iter().filter(|(_, name)| is_asked(name));
    let bound = bound.map(|(person, _)| person.uuid());
    let personal = asked.iter().map(|id| id.uuid());
    let condition = Condition::any()
        .add(person::Column::PersonalWorkspaceId.is_in(personal))
        .add(person::Column::Id.is_in(bound));
    let people = person::Entity::find().filter(condition);
    let people = people.all(txn.conn()).await?;
    let cards = cards_of(txn, bindings, people).await?;
    let owns_one = |card: &PersonCard| asked.contains(&card.own_workspace.id);
    Ok(cards.into_values().filter(owns_one).collect())
}

async fn cards_of(
    txn: &Txn,
    bindings: &Bindings,
    people: Vec<person::Model>,
) -> Result<BTreeMap<PersonId, PersonCard>, DbErr> {
    let ends = ends_of_visitors(txn, &people).await?;
    let mut own = own_workspaces(txn, bindings, &people).await?;
    let mut cards = BTreeMap::new();
    for person in people {
        let id = PersonId(person.id);
        let card = own.remove(&id).and_then(|workspace| {
            let ends_at = ends.get(&id).copied();
            card_of(person, ends_at, workspace)
        });
        let Some(card) = card else {
            tracing::warn!(person = %id, "left out: no workspace belongs to this person");
            continue;
        };
        cards.insert(id, card);
    }
    Ok(cards)
}

/// A visitor whose start is gone is on the way out, and counts as nobody.
fn card_of(
    person: person::Model,
    ends_at: Option<OffsetDateTime>,
    own_workspace: Workspace,
) -> Option<PersonCard> {
    let kind = match person.kind {
        Kind::Account => PersonKind::Account {
            email_proven: person.email_proven,
        },
        Kind::Visitor => PersonKind::Visitor { ends_at: ends_at? },
    };
    Some(PersonCard {
        id: PersonId(person.id),
        name: person.name,
        email: person.email,
        kind,
        own_workspace,
    })
}

async fn ends_of_visitors(
    txn: &Txn,
    people: &[person::Model],
) -> Result<BTreeMap<PersonId, OffsetDateTime>, DbErr> {
    let visitors = people.iter().filter(|one| one.kind == Kind::Visitor);
    let visitors: Vec<Uuid> = visitors.map(|one| one.id).collect();
    if visitors.is_empty() {
        return Ok(BTreeMap::new());
    }
    let starts = visitor_start::Entity::find()
        .filter(visitor_start::Column::PersonId.is_in(visitors))
        .all(txn.conn())
        .await?;
    let ends = starts.into_iter();
    Ok(ends
        .map(|start| (PersonId(start.person_id), start.ends_at))
        .collect())
}

async fn own_workspaces(
    txn: &Txn,
    bindings: &Bindings,
    people: &[person::Model],
) -> Result<BTreeMap<PersonId, Workspace>, DbErr> {
    let mut personal = BTreeMap::new();
    let mut bound = BTreeMap::new();
    for person in people {
        let id = PersonId(person.id);
        match (bindings.get(&id), person.personal_workspace_id) {
            (Some(name), _) => drop(bound.insert(id, name)),
            (None, Some(workspace)) => drop(personal.insert(WorkspaceId(workspace), id)),
            (None, None) => {}
        }
    }
    let mut own = BTreeMap::new();
    if !personal.is_empty() {
        let found = workspaces::by_ids(txn, personal.keys().copied()).await?;
        let found = found.into_iter();
        own.extend(found.filter_map(|one| Some((*personal.get(&one.id)?, one))));
    }
    let names: BTreeSet<&WorkspaceName> = bound.values().copied().collect();
    for name in names {
        let Some(workspace) = workspaces::by_name(txn, name).await? else {
            continue;
        };
        let its_people = bound.iter().filter(|(_, bound)| **bound == name);
        own.extend(its_people.map(|(person, _)| (*person, workspace.clone())));
    }
    Ok(own)
}
