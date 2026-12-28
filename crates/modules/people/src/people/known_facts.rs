// SPDX-License-Identifier: Apache-2.0
//! What is known about the people of a project, as facts. Whoever writes one of the details, by a form, a file or a part,
//! comes through here, and it is the only place where a fact and its copy on the row of the person are written.

use std::collections::BTreeSet;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::name::DeclName;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_db::DbErr;
use ever_pinler_people_api::{
    AllowsMail, Basis, ContactId, ContactPart, FACTS_OF_ONE, FactId, FactValue, FactsOfOne,
    FillRule, MAX_FACTS, NewFact, PersonField, Profile, PutFacts, Source, SourceKind,
    UpdateContact, check_facts, person_not_found, too_many_facts,
};
use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::fields::{self, FieldsOfDetails};
use super::merge::Take;
use super::whole::Whole;
use super::{Halt, People, details};
use crate::companies::NewPlace;
use crate::facts::{Notebook, Prefer, Written, is_of_the_people};
use crate::tables::kinds::Subject;
use crate::tables::{fact, field};

const ONLY_ONE: &str = "must be left out, because a person has one of these at a time";

/// Who says something about somebody, where they have it from, and whether it may take the place of what is there.
#[derive(Clone, Copy)]
pub(super) struct Said<'a> {
    pub(super) rule: FillRule,
    pub(super) source: &'a Source,
    pub(super) by: &'a Actor,
    pub(super) fields: &'a FieldsOfDetails,
}

/// One step on what is known about somebody.
enum Step {
    /// Something was seen. What was seen later stays.
    Seen(NewFact),
    /// Somebody says that it is so now.
    Said(NewFact),
    Cleared(DeclName),
}

/// Everything known about somebody: what counts now, and what was there before.
pub(crate) struct AllFacts {
    /// The fields of the people themselves, the own ones of the project too, each with its fact when there is one.
    pub(crate) fields: Vec<(PersonField, Option<fact::Model>)>,
    /// The facts of other parts.
    pub(crate) others: Vec<fact::Model>,
    /// The latest first.
    pub(crate) earlier: Vec<fact::Model>,
}

/// The source of what somebody writes by hand, or a part from what it holds.
pub(crate) fn typed_by(actor: &Actor, at: OffsetDateTime) -> Source {
    let kind = match actor {
        Actor::Module(_) => SourceKind::Synced,
        Actor::Person(_)
        | Actor::LocalOwner
        | Actor::Key { .. }
        | Actor::OperatorKey
        | Actor::Assistant { .. } => SourceKind::Typed,
    };
    Source {
        kind,
        place: String::new(),
        host: None,
        at,
        basis: Basis::None,
        allows_mail: AllowsMail::Unknown,
    }
}

/// Takes each step in the notebook and in the copies, and says which parts of somebody changed.
fn take(
    notebook: &mut Notebook<'_>,
    copies: &mut Profile,
    steps: &[Step],
    by: &Actor,
) -> Vec<ContactPart> {
    let mut parts = Vec::new();
    for step in steps {
        let (name, value, is_other) = match step {
            Step::Seen(fact) => (&fact.name, Some(&fact.value), notebook.put(fact, by)),
            Step::Said(fact) => (&fact.name, Some(&fact.value), notebook.say(fact, by)),
            Step::Cleared(name) => {
                // A copy whose fact is gone goes too.
                let was_there = notebook.clear(name, None) || details::says(copies, name);
                (name, None, was_there)
            }
        };
        if is_other {
            details::copy(copies, name, value);
            parts.push(details::part_of(name));
        }
    }
    parts.sort_unstable();
    parts.dedup();
    parts
}

/// Which value stands of a field two people have, by what somebody chose or without a choice. What other parts know follows
/// the time it was seen either way.
fn preferred(name: &DeclName, chosen: Option<&BTreeSet<Take>>) -> Prefer {
    let is_kept = match chosen {
        Some(chosen) if chosen.contains(&Take::Field(name.clone())) => return Prefer::Theirs,
        Some(_) => is_of_the_people(name.as_str()),
        None => details::has_copy(name),
    };
    if is_kept { Prefer::Own } else { Prefer::Newer }
}

impl People<'_> {
    /// Puts new details of somebody whose row this holds into the ones they have, and says what changed.
    pub(super) async fn fill(
        &self,
        whole: &mut Whole,
        new: Profile,
        said: Said<'_>,
    ) -> Result<Vec<ContactPart>, DbErr> {
        let now = self.now();
        // What fills an empty place is as old as its source. Whoever writes over something says that it is so now.
        let observed_at = match said.rule {
            FillRule::EmptyOnly => said.source.at.min(now),
            FillRule::Overwrite => now,
        };
        let mut copies = details::of(&whole.person);
        let mut after = copies.clone();
        details::fill(&mut after, new, said.rule);
        let has_other_note = after.note != copies.note;
        copies.note.clone_from(&after.note);
        let steps = details::steps(&copies, after).into_iter();
        let steps = steps.map(|(name, text)| match text {
            None => Step::Cleared(name),
            Some(text) => Step::Said(NewFact {
                value: said.fields.value(&name, text),
                name,
                about: None,
                source: said.source.clone(),
                observed_at,
                ends_at: None,
            }),
        });
        let steps: Vec<Step> = steps.collect();
        let mut parts = Vec::new();
        if !steps.is_empty() {
            let id = whole.person.contact_id;
            let mut notebook = self.notebook(Subject::Person, id).await?;
            parts = take(&mut notebook, &mut copies, &steps, said.by);
            notebook.write().await?;
        }
        if has_other_note {
            parts.push(ContactPart::Note);
        }
        details::write(&mut whole.person, copies);
        Ok(parts)
    }

    /// Writes facts about one person, all or none, and answers the id of what stands there now for each.
    pub(crate) async fn put_facts(
        &self,
        put: &PutFacts,
        facts: Vec<NewFact>,
    ) -> Result<Vec<FactId>, Halt> {
        let facts = self.as_details(put.contact, &put.actor, facts)?;
        let steps: Vec<Step> = facts.iter().cloned().map(Step::Seen).collect();
        let after = self.take_steps(put.contact, &steps, &put.actor).await?;
        // A field somebody emptied after a sighting stays empty, and the answer is the value it had.
        let ids = facts.iter().map(|fact| {
            let id = after.last_id(&fact.name, fact.about);
            id.ok_or(Halt::Overtaken)
        });
        ids.collect()
    }

    /// Writes what somebody types about one person, each a field and its new text. Without a text it is cleared.
    pub(crate) async fn save_facts(
        &self,
        contact: ContactId,
        given: Vec<(String, Option<String>)>,
        actor: Actor,
    ) -> Result<(), Halt> {
        if given.len() > MAX_FACTS {
            let path = "facts".to_owned();
            let message = format!("may hold at most {MAX_FACTS}");
            return Err(check_facts(vec![FieldProblem { path, message }]).into());
        }
        let declared = self.declared_fields().await?;
        let now = self.now();
        let mut facts = Vec::new();
        let mut cleared = Vec::new();
        let mut errors = Vec::new();
        let mut seen = BTreeSet::new();
        for (index, (name, text)) in given.into_iter().enumerate() {
            let field = declared.iter().find(|field| field.name.as_str() == name);
            let Some(field) = field else {
                errors.push(wrong(index, "name", "must be a field of the people here"));
                continue;
            };
            if !seen.insert(name) {
                errors.push(wrong(index, "name", "is here twice"));
                continue;
            }
            let text = text.filter(|text| !text.trim().is_empty());
            let Some(text) = text else {
                cleared.push(Step::Cleared(field.name.clone()));
                continue;
            };
            let read = fields::read_value(field, &text).map_err(|why| vec![why]);
            let read = read.and_then(|value| self.as_detail(contact, &actor, &field.name, value));
            match read {
                Err(why) => errors.extend(why.iter().map(|why| wrong(index, "value", why))),
                Ok(value) => facts.push(NewFact {
                    name: field.name.clone(),
                    value,
                    about: None,
                    source: typed_by(&actor, now),
                    observed_at: now,
                    ends_at: None,
                }),
            }
        }
        if !errors.is_empty() {
            return Err(check_facts(errors).into());
        }
        let put = PutFacts {
            project: self.project,
            contact,
            facts,
            actor,
        };
        // Nothing of it is wrong any more, but a text can hold an address that is not kept.
        let facts = put
            .check(&declared)
            .map_err(|error| DbErr::Custom(error.to_string()))??;
        let said = facts.into_iter().map(Step::Said);
        let steps: Vec<Step> = said.chain(cleared).collect();
        self.take_steps(contact, &steps, &put.actor).await.map(drop)
    }

    /// Writes what somebody types into details of a person whose row this holds, and says what changed. Without a text a
    /// detail is cleared.
    pub(super) async fn say_details(
        &self,
        whole: &mut Whole,
        said: Vec<(DeclName, Option<String>)>,
        by: &Actor,
    ) -> Result<Vec<ContactPart>, DbErr> {
        let now = self.now();
        let steps = said.into_iter().map(|(name, text)| match text {
            None => Step::Cleared(name),
            Some(text) => Step::Said(NewFact {
                name,
                value: FactValue::Text(text),
                about: None,
                source: typed_by(by, now),
                observed_at: now,
                ends_at: None,
            }),
        });
        let steps: Vec<Step> = steps.collect();
        let id = whole.person.contact_id;
        let mut notebook = self.notebook(Subject::Person, id).await?;
        let mut copies = details::of(&whole.person);
        let parts = take(&mut notebook, &mut copies, &steps, by);
        notebook.write().await?;
        details::write(&mut whole.person, copies);
        Ok(parts)
    }

    /// Takes these steps about one person, and answers what is written about them afterwards.
    async fn take_steps(
        &self,
        contact: ContactId,
        steps: &[Step],
        by: &Actor,
    ) -> Result<Notebook<'_>, Halt> {
        let held = self.hold(contact).await?;
        let held = held.filter(|row| row.removed_at.is_none());
        let mut whole = self.whole(&held.ok_or_else(person_not_found)?).await?;
        let id = whole.person.contact_id;
        let mut notebook = self.notebook(Subject::Person, id).await?;
        let before = notebook.of_other_parts();
        let mut copies = details::of(&whole.person);
        let parts = take(&mut notebook, &mut copies, steps, by);
        let after = notebook.of_other_parts();
        if after > before && after > FACTS_OF_ONE {
            return Err(too_many_facts().into());
        }
        notebook.write().await?;
        details::write(&mut whole.person, copies);
        let new = NewPlace {
            parts: &parts,
            is_new: false,
            source: &typed_by(by, self.now()),
            by,
        };
        self.find_workplace(&mut whole.person, new).await?;
        self.keep(whole, parts).await?;
        Ok(notebook)
    }

    /// Gives the facts of somebody who goes to the one who stays, and to their details, and says what it wrote. Of two about
    /// the same thing [`preferred`] says which one stands. The one who goes keeps their own rows.
    pub(super) async fn give_facts(
        &self,
        stays: Uuid,
        goes: Uuid,
        chosen: Option<&BTreeSet<Take>>,
        copies: &mut Profile,
    ) -> Result<Written, DbErr> {
        let theirs = self.notebook(Subject::Person, goes).await?;
        let mut notebook = self.notebook(Subject::Person, stays).await?;
        for fact in notebook.take_over(&theirs, |name| preferred(name, chosen)) {
            details::copy(copies, &fact.name, Some(&fact.value));
        }
        notebook.save().await
    }

    /// The fields of the people themselves: those everybody has, and the own ones of the project in their order.
    pub(crate) async fn declared_fields(&self) -> Result<Vec<PersonField>, DbErr> {
        let own = self.fields().await?;
        let own = own.iter().filter(|field| field.is_there());
        let own = own.filter_map(field::Model::declared);
        Ok(details::declared().into_iter().chain(own).collect())
    }

    /// What still counts about these people, in their order. Whoever the project does not know is left out.
    pub(crate) async fn read_facts(
        &self,
        asked: &[ContactId],
        names: &[DeclName],
    ) -> Result<Vec<FactsOfOne>, DbErr> {
        let people = self.read(asked).await?;
        let ids = people.iter().map(|(_, whole)| whole.person.contact_id);
        let facts = self
            .known_facts(Subject::Person, &ids.collect(), Some(names))
            .await?;
        let of_one = people.into_iter().map(|(asked, whole)| {
            let id = whole.person.contact_id;
            let theirs = facts.iter().filter(|row| row.subject_id == id);
            let theirs = theirs.filter(|row| !whole.hides(&row.name));
            FactsOfOne {
                asked,
                facts: theirs.filter_map(fact::Model::fact).collect(),
            }
        });
        Ok(of_one.collect())
    }

    /// Everything known about one person.
    pub(crate) async fn everything_about(&self, contact: ContactId) -> Result<AllFacts, Halt> {
        let people = self.read(&[contact]).await?;
        let (_, whole) = people.first().ok_or_else(person_not_found)?;
        let id = whole.person.contact_id;
        let ids = BTreeSet::from([id]);
        let facts = self.known_facts(Subject::Person, &ids, None).await?;
        let (mut own, others): (Vec<_>, Vec<_>) = facts
            .into_iter()
            .partition(|row| is_of_the_people(&row.name));
        let fields = self.declared_fields().await?.into_iter().map(|field| {
            let place = own.iter().position(|row| row.name == field.name.as_str());
            let fact = place.map(|place| own.swap_remove(place));
            (field, fact)
        });
        let fields = fields.collect();
        let mut earlier = self.earlier_facts(Subject::Person, id).await?;
        earlier.retain(|row| !whole.hides(&row.name));
        Ok(AllFacts {
            fields,
            others,
            earlier,
        })
    }

    /// The facts as they are kept, or the refusal: a detail follows the rules of details, whoever writes it, and somebody
    /// has one of each.
    fn as_details(
        &self,
        contact: ContactId,
        actor: &Actor,
        mut facts: Vec<NewFact>,
    ) -> Result<Vec<NewFact>, Problem> {
        let mut errors = Vec::new();
        for (index, fact) in facts.iter_mut().enumerate() {
            if !is_of_the_people(fact.name.as_str()) {
                continue;
            }
            if fact.ends_at.is_some() {
                errors.push(wrong(index, "ends_at", ONLY_ONE));
            }
            match self.as_detail(contact, actor, &fact.name, fact.value.clone()) {
                Ok(value) => fact.value = value,
                Err(why) => errors.extend(why.iter().map(|why| wrong(index, "value", why))),
            }
        }
        if errors.is_empty() {
            Ok(facts)
        } else {
            Err(check_facts(errors))
        }
    }

    /// A value as the details keep it, or what is wrong with it.
    pub(crate) fn as_detail(
        &self,
        contact: ContactId,
        actor: &Actor,
        name: &DeclName,
        value: FactValue,
    ) -> Result<FactValue, Vec<String>> {
        let FactValue::Text(text) = value else {
            return Ok(value);
        };
        let text = text.trim();
        if text.is_empty() {
            return Err(vec!["must not be empty".to_owned()]);
        }
        let value = FactValue::Text(text.to_owned());
        let mut changes = Profile::default();
        details::copy(&mut changes, name, Some(&value));
        let alone = UpdateContact {
            project: self.project,
            contact,
            changes,
            address: None,
            source: None,
            actor: actor.clone(),
        };
        match alone.check() {
            Ok(_) => Ok(value),
            Err(problem) => {
                let errors = problem.errors.into_iter();
                Err(errors.map(|error| error.message).collect())
            }
        }
    }
}

fn wrong(index: usize, member: &str, message: &str) -> FieldProblem {
    FieldProblem {
        path: format!("facts.{index}.{member}"),
        message: message.to_owned(),
    }
}
