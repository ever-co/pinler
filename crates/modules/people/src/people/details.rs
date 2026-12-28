// SPDX-License-Identifier: Apache-2.0
//! The details of somebody, between their row, the facts and the contract.
//!
//! A detail is a fact, so it says where it is from and what it was before. The row of the person holds a copy of it, because
//! a list reads it there. Whoever writes the one writes the other in the same step.

use ever_pinler_audience_rule::compared;
use ever_pinler_core::name::DeclName;
use ever_pinler_people_api::{
    ContactPart, FactValue, FieldChoice, FieldKind, FillRule, InText, PersonField, Profile,
};

use super::fields;
use crate::tables::person;

/// A detail that is one text: the name of its fact, what people read, and its member of the contract.
struct Detail {
    name: DeclName,
    label: &'static str,
    part: ContactPart,
    of: fn(&mut Profile) -> &mut Option<String>,
}

pub(crate) const FIRST_NAME: DeclName = DeclName::from_static("people.first-name");
pub(crate) const LAST_NAME: DeclName = DeclName::from_static("people.last-name");

const DETAILS: [Detail; 7] = [
    Detail {
        name: FIRST_NAME,
        label: "first name",
        part: ContactPart::Name,
        of: |profile| &mut profile.first_name,
    },
    Detail {
        name: LAST_NAME,
        label: "last name",
        part: ContactPart::Name,
        of: |profile| &mut profile.last_name,
    },
    Detail {
        name: COMPANY,
        label: "company",
        part: ContactPart::Company,
        of: |profile| &mut profile.company,
    },
    Detail {
        name: DeclName::from_static("people.phone"),
        label: "phone number",
        part: ContactPart::Phone,
        of: |profile| &mut profile.phone,
    },
    Detail {
        name: DeclName::from_static("people.country"),
        label: "country",
        part: ContactPart::Place,
        of: |profile| &mut profile.country,
    },
    Detail {
        name: DeclName::from_static("people.language"),
        label: "language",
        part: ContactPart::Place,
        of: |profile| &mut profile.locale,
    },
    Detail {
        name: DeclName::from_static("people.time-zone"),
        label: "time zone",
        part: ContactPart::Place,
        of: |profile| &mut profile.time_zone,
    },
];

/// Where they work, as somebody wrote it.
pub(crate) const COMPANY: DeclName = DeclName::from_static("people.company");
/// What somebody does where they work. It has no copy on the row.
pub(crate) const ROLE: DeclName = DeclName::from_static("people.role");
/// What came of it.
pub(crate) const OUTCOME: DeclName = DeclName::from_static("people.outcome");

/// The fields this module itself knows about everybody, beside those a project has of its own.
pub(crate) fn declared() -> Vec<PersonField> {
    let field = |name: DeclName, label: &str, kind: FieldKind| PersonField {
        name,
        label: label.to_owned(),
        phrase: None,
        kind,
        has_about: false,
        in_text: InText::Yes,
    };
    let details = DETAILS.into_iter();
    let details = details.map(|one| field(one.name, one.label, FieldKind::Text));
    let mut fields: Vec<PersonField> = details.collect();
    fields.push(field(ROLE, "role", FieldKind::Text));
    let outcomes = ["won", "lost", "open"].map(|value| FieldChoice {
        value: value.to_owned(),
        label: value.to_owned(),
    });
    fields.push(PersonField {
        in_text: InText::Never,
        ..field(OUTCOME, "outcome", FieldKind::Choice(outcomes.into()))
    });
    fields
}

/// Whether the row of a person holds a copy of this fact.
pub(super) fn has_copy(name: &DeclName) -> bool {
    let mut details = DETAILS.into_iter();
    details.any(|one| one.name == *name) || fields::key_of(name.as_str()).is_some()
}

/// Whether the details have a value for this fact.
pub(super) fn says(profile: &Profile, name: &DeclName) -> bool {
    if let Some(key) = fields::key_of(name.as_str()) {
        return profile.custom.contains_key(&key);
    }
    let detail = DETAILS.into_iter().find(|one| one.name == *name);
    detail.is_some_and(|detail| (detail.of)(&mut profile.clone()).is_some())
}

/// Which part of somebody a fact changes.
pub(crate) fn part_of(name: &DeclName) -> ContactPart {
    let mut details = DETAILS.into_iter();
    match details.find(|one| one.name == *name) {
        Some(detail) => detail.part,
        None if *name == OUTCOME => ContactPart::Outcome,
        None if fields::key_of(name.as_str()).is_some() => ContactPart::Custom,
        None => ContactPart::Facts,
    }
}

pub(crate) fn of(person: &person::Model) -> Profile {
    Profile {
        first_name: person.first_name.clone(),
        last_name: person.last_name.clone(),
        company: person.company.clone(),
        phone: person.phone.clone(),
        country: person.country.clone(),
        locale: person.language.clone(),
        time_zone: person.time_zone.clone(),
        note: person.note.clone(),
        custom: person.own_fields.0.clone(),
    }
}

/// Writes the details into a row, with the name as it is compared.
pub(crate) fn write(person: &mut person::Model, profile: Profile) {
    person.name = profile.name();
    person.name_form = person.name.as_deref().map(compared);
    person.first_name = profile.first_name;
    person.last_name = profile.last_name;
    person.company = profile.company;
    person.phone = profile.phone;
    person.country = profile.country;
    person.language = profile.locale;
    person.time_zone = profile.time_zone;
    person.note = profile.note;
    person.own_fields = person::OwnFields(profile.custom);
}

/// The same by the name as a table keeps it.
pub(crate) fn copy_named(profile: &mut Profile, name: &str, value: Option<&FactValue>) {
    if let Ok(name) = DeclName::parse(name) {
        copy(profile, &name, value);
    }
}

/// Writes the copy of a fact into the details, or clears it. A fact without a copy changes nothing.
pub(super) fn copy(profile: &mut Profile, name: &DeclName, value: Option<&FactValue>) {
    let text = value.map(fields::text_of);
    if let Some(key) = fields::key_of(name.as_str()) {
        match text {
            Some(text) => drop(profile.custom.insert(key, text)),
            None => drop(profile.custom.remove(&key)),
        }
        return;
    }
    let detail = DETAILS.into_iter().find(|one| one.name == *name);
    if let Some(detail) = detail {
        *(detail.of)(profile) = text;
    }
}

/// The facts that make the details before into the details after: each with its new text, or nothing when it is cleared.
pub(super) fn steps(before: &Profile, mut after: Profile) -> Vec<(DeclName, Option<String>)> {
    let mut before = before.clone();
    let mut steps = Vec::new();
    for Detail { name, of, .. } in DETAILS {
        let new = of(&mut after).take();
        if *of(&mut before) != new {
            steps.push((name, new));
        }
    }
    let mut keys: Vec<&String> = before.custom.keys().chain(after.custom.keys()).collect();
    keys.sort_unstable();
    keys.dedup();
    for key in keys {
        let new = after.custom.get(key);
        if before.custom.get(key) == new {
            continue;
        }
        if let Some(name) = fields::fact_name(key) {
            steps.push((name, new.cloned()));
        }
    }
    steps
}

/// Everything a search looks through, in one text. People are found by their name and company, by each login, and by the
/// address they have and each they had.
pub(super) fn search_form(person: &person::Model, also: &[person::Model]) -> String {
    let own = [&person.name, &person.address, &person.company];
    let every = std::iter::once(person).chain(also);
    let known_by = every.flat_map(|row| [&row.login, &row.first_address]);
    let mut parts: Vec<&str> = Vec::new();
    for part in own.into_iter().chain(known_by).flatten() {
        if !parts.contains(&part.as_str()) {
            parts.push(part);
        }
    }
    compared(&parts.join(" "))
}

/// Puts new details into the known ones. An empty text clears one when it may be written over.
pub(super) fn fill(known: &mut Profile, new: Profile, rule: FillRule) {
    let texts = [
        (&mut known.first_name, new.first_name),
        (&mut known.last_name, new.last_name),
        (&mut known.company, new.company),
        (&mut known.phone, new.phone),
        (&mut known.country, new.country),
        (&mut known.locale, new.locale),
        (&mut known.time_zone, new.time_zone),
        (&mut known.note, new.note),
    ];
    for (known, new) in texts {
        let may_write = rule == FillRule::Overwrite || known.is_none();
        if may_write && new.is_some() {
            *known = new.filter(|text| !text.is_empty());
        }
    }
    for (key, value) in new.custom {
        let may_write = rule == FillRule::Overwrite || !known.custom.contains_key(&key);
        if may_write && value.is_empty() {
            known.custom.remove(&key);
        } else if may_write {
            known.custom.insert(key, value);
        }
    }
}
