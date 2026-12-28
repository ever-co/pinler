// SPDX-License-Identifier: Apache-2.0
//! Somebody of a project, put together from their rows.

use std::collections::BTreeMap;

use ever_pinler_mail_api::Address;
use ever_pinler_people_api::{Contact, ContactId, Elsewhere, Profile};
use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::{details, fields, sources};
use crate::tables::{company, person, source, tag};

/// Somebody with all their ids in a project, where they come from, and their tags.
#[derive(Debug, Clone)]
pub(crate) struct Whole {
    pub(crate) person: person::Model,
    /// The rows of the ids that lead to them, the oldest first.
    pub(crate) also: Vec<person::Model>,
    /// Where they come from under all of their ids, the oldest first, as the rows say it. [`Self::places`] says it for the
    /// person.
    pub(super) sources: Vec<source::Model>,
    /// In the order of the alphabet.
    pub(crate) tags: Vec<tag::Model>,
    /// The company they work at.
    pub(crate) workplace: Option<company::Model>,
    /// The own fields the project removed. Their values stay on the row until they go for good, and nobody sees them.
    pub(super) hidden: Vec<String>,
}

/// The people these rows are about, each by the id they have. Somebody who was removed is left out.
pub(super) fn put_together(
    rows: Vec<person::Model>,
    sources: &[source::Model],
    tags: &[(Uuid, tag::Model)],
    companies: &BTreeMap<Uuid, company::Model>,
    hidden: &[String],
) -> BTreeMap<Uuid, Whole> {
    let (people, others): (Vec<_>, Vec<_>) =
        rows.into_iter().partition(|row| row.merged_into.is_none());
    let whole = |person: person::Model| Whole {
        person,
        also: Vec::new(),
        sources: Vec::new(),
        tags: Vec::new(),
        workplace: None,
        hidden: hidden.to_vec(),
    };
    let people = people.into_iter().filter(|row| row.removed_at.is_none());
    let mut found: BTreeMap<Uuid, Whole> = people.map(|row| (row.contact_id, whole(row))).collect();
    for row in others {
        let main = row.merged_into.and_then(|main| found.get_mut(&main));
        if let Some(main) = main {
            main.also.push(row);
        }
    }
    for one in found.values_mut() {
        let theirs = sources.iter().filter(|row| one.is(row.subject_id));
        one.sources = theirs.cloned().collect();
        one.tags = tags_of(one.person.contact_id, tags);
        let at = one.person.company_id.and_then(|id| companies.get(&id));
        one.workplace = at.cloned();
    }
    found
}

fn tags_of(person: Uuid, tags: &[(Uuid, tag::Model)]) -> Vec<tag::Model> {
    let theirs = tags.iter().filter(|(whose, _)| *whose == person);
    let mut tags: Vec<tag::Model> = theirs.map(|(_, tag)| tag.clone()).collect();
    tags.sort_by(|one, other| one.form.cmp(&other.form));
    tags
}

impl Whole {
    /// Every id they have in the project.
    pub(crate) fn ids(&self) -> Vec<Uuid> {
        let rows = std::iter::once(&self.person).chain(&self.also);
        rows.map(|row| row.contact_id).collect()
    }

    /// Since when the project knows them.
    pub(crate) fn known_since(&self) -> OffsetDateTime {
        let also = self.also.iter().map(|row| row.created_at);
        also.fold(self.person.created_at, OffsetDateTime::min)
    }

    pub(super) fn is(&self, id: Uuid) -> bool {
        self.row(id).is_some()
    }

    /// The row of one of their ids.
    pub(super) fn row(&self, id: Uuid) -> Option<&person::Model> {
        let mut rows = std::iter::once(&self.person).chain(&self.also);
        rows.find(|row| row.contact_id == id)
    }

    /// Where they come from, the oldest first. A place that gave the address of somebody who was merged into them speaks
    /// for it only when that is the one they have.
    pub(crate) fn places(&self) -> Vec<source::Model> {
        let places = self.sources.iter().cloned();
        let places = places.map(|mut row| {
            row.gave_address = self.speaks_for_address(&row);
            row
        });
        places.collect()
    }

    /// Whether a fact with this name is in a field the project removed.
    pub(super) fn hides(&self, name: &str) -> bool {
        fields::key_of(name).is_some_and(|key| self.hidden.contains(&key))
    }

    /// Their details, without the fields the project removed.
    pub(crate) fn profile(&self) -> Profile {
        let mut profile = details::of(&self.person);
        profile.custom.retain(|key, _| !self.hidden.contains(key));
        profile
    }

    /// Whether this place, one that was struck too, gave the address they have.
    pub(super) fn speaks_for_address(&self, place: &source::Model) -> bool {
        let came_with = self.row(place.subject_id);
        place.gave_address && came_with.is_some_and(|one| one.address == self.person.address)
    }

    /// The person as other modules see them.
    pub(crate) fn contact(&self) -> Contact {
        let person = &self.person;
        let every = || std::iter::once(person).chain(&self.also);
        let mut places = Vec::new();
        for place in self.places().iter().map(sources::known) {
            if !places.contains(&place) {
                places.push(place);
            }
        }
        Contact {
            id: ContactId(person.contact_id),
            also: self
                .also
                .iter()
                .map(|row| ContactId(row.contact_id))
                .collect(),
            address: self.address(),
            elsewhere: every().filter_map(elsewhere).collect(),
            profile: self.profile(),
            tags: self.tags.iter().map(|tag| tag.name.clone()).collect(),
            sources: places,
            example: person.example,
            known_since: self.known_since(),
            changed_at: person.updated_at,
        }
    }

    pub(super) fn address(&self) -> Option<Address> {
        Address::parse(self.person.address.as_deref()?).ok()
    }
}

fn elsewhere(row: &person::Model) -> Option<Elsewhere> {
    Some(Elsewhere {
        host: row.host.clone()?,
        login: row.login.clone()?,
        link: row.link.clone()?,
    })
}
