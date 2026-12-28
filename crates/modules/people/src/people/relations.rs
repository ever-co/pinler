// SPDX-License-Identifier: Apache-2.0
//! What somebody looks after, and who introduced them. A person writes it down, and nothing here is ever worked out.

use std::collections::BTreeSet;

use ever_pinler_audience_rule::compared;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::problem::FieldProblem;
use ever_pinler_db::DbErr;
use ever_pinler_people_api::{ContactId, ContactPart, check_details, person_not_found};
use sea_orm::entity::prelude::*;
use sea_orm::{
    Condition, IntoActiveModel as _, QueryOrder as _, QuerySelect as _, QueryTrait as _,
};

use super::positions::NAME_LENGTH;
use super::whole::Whole;
use super::{Halt, People};
use crate::tables::kinds::RelationKind;
use crate::tables::person;
use crate::tables::relation::{self, Column as C};
use crate::tables::source::By;

/// How many of each kind somebody has.
const MOST: usize = 20;

/// How many of the people somebody introduced are told with them.
const MOST_INTRODUCED: u64 = 100;

/// Who introduced somebody: a person of the project, or somebody it only knows by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Introducer {
    Known(ContactId),
    Named(String),
}

/// What somebody types about a person and others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Relations {
    pub(crate) looks_after: Vec<String>,
    pub(crate) introduced_by: Vec<Introducer>,
}

/// Somebody at the other end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Other {
    /// Nothing for somebody the project does not know.
    pub(crate) id: Option<Uuid>,
    /// Their name, or how else they are known.
    pub(crate) name: String,
}

/// What is written down about a person and others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ties {
    pub(crate) looks_after: Vec<String>,
    pub(crate) introduced_by: Vec<Other>,
    /// The first ones they introduced.
    pub(crate) introduced: Vec<Other>,
    /// How many they introduced.
    pub(crate) introduced_count: u64,
}

/// A relation of somebody as it is told.
#[derive(Debug, Clone)]
struct Tie {
    row: Uuid,
    kind: RelationKind,
    other: Option<Uuid>,
    /// What is written there, or how the person at the other end is called.
    name: String,
}

impl Tie {
    fn end(&self) -> End {
        End {
            kind: self.kind,
            other: self.other,
            name: self.other.is_none().then(|| self.name.clone()),
        }
    }
}

/// Somebody who was two people can have the same relation twice, and is told it once.
fn each_once(ties: &[Tie]) -> Vec<&Tie> {
    let mut once: Vec<&Tie> = Vec::new();
    for tie in ties {
        if !once.iter().any(|other| other.end().is_same(&tie.end())) {
            once.push(tie);
        }
    }
    once
}

/// The other end of a relation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct End {
    kind: RelationKind,
    other: Option<Uuid>,
    name: Option<String>,
}

impl End {
    /// Whether both lead to the same, however it is written.
    fn is_same(&self, other: &Self) -> bool {
        let form = |end: &Self| end.name.as_deref().map(compared);
        (self.kind, self.other) == (other.kind, other.other) && form(self) == form(other)
    }
}

fn wrong(path: String, message: &str) -> FieldProblem {
    let message = message.to_owned();
    FieldProblem { path, message }
}

/// The name without spaces around it, or what is wrong with it.
fn name(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("must not be empty".to_owned());
    }
    if text.chars().count() > NAME_LENGTH {
        return Err(format!("must be at most {NAME_LENGTH} characters"));
    }
    Ok(text.to_owned())
}

fn called(whole: &Whole) -> String {
    called_by(&whole.person)
}

/// How somebody is called who may have no name.
fn called_by(person: &person::Model) -> String {
    let known = [&person.name, &person.address, &person.login];
    let first = known.into_iter().flatten().next();
    first.cloned().unwrap_or_default()
}

impl People<'_> {
    fn relations(&self) -> Condition {
        Condition::all()
            .add(C::WorkspaceId.eq(self.workspace()))
            .add(C::ProjectId.eq(self.project.uuid()))
    }

    /// What is written down about somebody themselves, as far as it is told: not what leads to somebody who was removed, and
    /// not what leads to one who is the same person now.
    async fn own_ties(&self, whole: &Whole) -> Result<Vec<Tie>, DbErr> {
        let ids = whole.ids();
        let rows = relation::Entity::find()
            .filter(self.relations().add(C::ContactId.is_in(ids.clone())))
            .order_by_asc(C::WrittenAt)
            .order_by_asc(C::Id)
            .all(self.txn.conn())
            .await?;
        let others = rows.iter().filter_map(|row| row.other_id);
        let others: BTreeSet<ContactId> = others.map(ContactId).collect();
        let others: Vec<ContactId> = others.into_iter().collect();
        let others = self.read(&others).await?;
        let ties = rows.into_iter().filter_map(|row| {
            let (other, name) = match (row.other_id, row.name) {
                (None, Some(name)) => (None, name),
                (Some(id), _) if !ids.contains(&id) => {
                    let (_, other) = others.iter().find(|(asked, _)| asked.uuid() == id)?;
                    (Some(other.person.contact_id), called(other))
                }
                _ => return None,
            };
            Some(Tie {
                row: row.id,
                kind: row.kind,
                other,
                name,
            })
        });
        Ok(ties.collect())
    }

    /// Writes down what somebody looks after and who introduced them. It is exactly this afterwards. What is not told stays
    /// as it is.
    pub(crate) async fn save_relations(
        &self,
        contact: ContactId,
        wanted: &Relations,
        actor: &Actor,
    ) -> Result<(), Halt> {
        let held = self.hold(contact).await?;
        let held = held.filter(|row| row.removed_at.is_none());
        let whole = self.whole(&held.ok_or_else(person_not_found)?).await?;
        let mut goes = self.own_ties(&whole).await?;
        let mut comes: Vec<End> = Vec::new();
        for end in self.ends(&whole, wanted, &goes).await? {
            if !comes.iter().any(|one| one.is_same(&end)) {
                comes.push(end);
            }
        }
        comes.retain(|end| {
            let is_there = goes.iter().any(|tie| tie.end() == *end);
            if is_there {
                // Of somebody who was two people each row stays: they can be parted again.
                goes.retain(|tie| !tie.end().is_same(end));
            }
            !is_there
        });
        if goes.is_empty() && comes.is_empty() {
            return Ok(());
        }
        if !goes.is_empty() {
            let gone = goes.iter().map(|tie| tie.row);
            relation::Entity::delete_many()
                .filter(self.relations().add(C::Id.is_in(gone)))
                .exec(self.txn.conn())
                .await?;
        }
        if !comes.is_empty() {
            let id = whole.person.contact_id;
            let rows = comes.into_iter().map(|end| {
                let row = self.a_relation(id, end, actor);
                row.into_active_model().reset_all()
            });
            relation::Entity::insert_many(rows)
                .exec_without_returning(self.txn.conn())
                .await?;
        }
        self.keep(whole, vec![ContactPart::Facts]).await.map(drop)
    }

    fn a_relation(&self, contact: Uuid, end: End, actor: &Actor) -> relation::Model {
        relation::Model {
            workspace_id: self.workspace(),
            id: self.cx.ids().next(),
            project_id: self.project.uuid(),
            contact_id: contact,
            kind: end.kind,
            other_id: end.other,
            name: end.name,
            written_by: By(actor.clone()),
            written_at: self.now(),
        }
    }

    /// What somebody typed, as it is kept, or everything that is wrong with it.
    async fn ends(&self, whole: &Whole, wanted: &Relations, had: &[Tie]) -> Result<Vec<End>, Halt> {
        let mut errors = Vec::new();
        let had = each_once(had);
        for (path, kind, count) in [
            (
                "looksAfter",
                RelationKind::LooksAfter,
                wanted.looks_after.len(),
            ),
            (
                "introducedBy",
                RelationKind::IntroducedBy,
                wanted.introduced_by.len(),
            ),
        ] {
            // Somebody who was two people can have more. Those may stay.
            let had = had.iter().filter(|tie| tie.kind == kind).count();
            if count > MOST.max(had) {
                errors.push(wrong(path.to_owned(), &format!("may hold at most {MOST}")));
            }
        }
        let mut ends = Vec::new();
        let named = |kind: RelationKind, name: String| End {
            kind,
            other: None,
            name: Some(name),
        };
        for (index, text) in wanted.looks_after.iter().enumerate() {
            match name(text) {
                Ok(name) => ends.push(named(RelationKind::LooksAfter, name)),
                Err(why) => errors.push(wrong(format!("looksAfter.{index}"), &why)),
            }
        }
        let ids = wanted.introduced_by.iter().filter_map(|one| match one {
            Introducer::Known(id) => Some(*id),
            Introducer::Named(_) => None,
        });
        let ids: Vec<ContactId> = ids.take(MOST.max(had.len())).collect();
        let known = self.read(&ids).await?;
        for (index, one) in wanted.introduced_by.iter().enumerate() {
            let id = match one {
                Introducer::Named(text) => {
                    match name(text) {
                        Ok(name) => ends.push(named(RelationKind::IntroducedBy, name)),
                        Err(why) => errors.push(wrong(format!("introducedBy.{index}.name"), &why)),
                    }
                    continue;
                }
                Introducer::Known(id) => id,
            };
            let path = format!("introducedBy.{index}.personId");
            let other = known.iter().find(|(asked, _)| asked == id);
            let Some((_, other)) = other else {
                errors.push(wrong(path, "must be a person of this project"));
                continue;
            };
            let other = other.person.contact_id;
            if other == whole.person.contact_id {
                errors.push(wrong(path, "must be somebody else"));
                continue;
            }
            ends.push(End {
                kind: RelationKind::IntroducedBy,
                other: Some(other),
                name: None,
            });
        }
        if errors.is_empty() {
            Ok(ends)
        } else {
            Err(check_details(errors).into())
        }
    }

    /// What is written down about somebody and others, from both ends. Whoever was removed since is left out.
    pub(crate) async fn ties_of(&self, whole: &Whole) -> Result<Ties, DbErr> {
        let own = self.own_ties(whole).await?;
        let of_kind = |kind: RelationKind| {
            let ties = each_once(&own)
                .into_iter()
                .filter(move |tie| tie.kind == kind);
            ties.collect::<Vec<_>>()
        };
        let looks_after = of_kind(RelationKind::LooksAfter).into_iter();
        let introduced_by = of_kind(RelationKind::IntroducedBy).into_iter();
        let (introduced, introduced_count) = self.introduced_by(whole).await?;
        Ok(Ties {
            looks_after: looks_after.map(|tie| tie.name.clone()).collect(),
            introduced_by: introduced_by
                .map(|tie| Other {
                    id: tie.other,
                    name: tie.name.clone(),
                })
                .collect(),
            introduced,
            introduced_count,
        })
    }

    /// The first people somebody introduced, and how many they are.
    async fn introduced_by(&self, whole: &Whole) -> Result<(Vec<Other>, u64), DbErr> {
        use person::Column as P;
        let ids = whole.ids();
        let theirs = relation::Entity::find()
            .select_only()
            .column(C::ContactId)
            .filter(self.relations().add(C::OtherId.is_in(ids)))
            .into_query();
        // Somebody can have been introduced under an id that leads to them since a merge.
        let leading = person::Entity::find()
            .select_only()
            .column(P::MergedInto)
            .filter(self.persons().add(P::ContactId.in_subquery(theirs.clone())))
            .filter(P::MergedInto.is_not_null())
            .into_query();
        let which = Condition::any()
            .add(P::ContactId.in_subquery(theirs))
            .add(P::ContactId.in_subquery(leading));
        let people = person::Entity::find()
            .filter(self.persons().add(which))
            .filter(P::MergedInto.is_null())
            .filter(P::RemovedAt.is_null())
            // Nobody introduced themselves, however many they were.
            .filter(P::ContactId.ne(whole.person.contact_id));
        let first = people
            .clone()
            .order_by_asc(P::CreatedAt)
            .order_by_asc(P::ContactId)
            .limit(MOST_INTRODUCED)
            .all(self.txn.conn())
            .await?;
        let mut count = first.len() as u64;
        if count == MOST_INTRODUCED {
            count = people.count(self.txn.conn()).await?;
        }
        let first = first.iter().map(|person| Other {
            id: Some(person.contact_id),
            name: called_by(person),
        });
        Ok((first.collect(), count))
    }
}
