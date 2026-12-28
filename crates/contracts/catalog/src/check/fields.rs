// SPDX-License-Identifier: Apache-2.0

use super::Report;
use crate::fields::read_pattern;
use crate::{Field, FieldKind, Fields, Named};

pub(super) fn check(fields: &Fields, place: &str, notes: &mut Report) {
    let is_object = fields.kind == FieldKind::Object;
    notes.add_unless(is_object, &format!("{place}.type"), "must be object");
    let choices = fields.any_of.iter().flat_map(|choice| &choice.required);
    check_required(
        &fields.properties,
        choices.chain(&fields.required),
        place,
        notes,
    );
    check_all(&fields.properties, place, notes);
}

fn check_required<'a>(
    properties: &Named<Field>,
    required: impl Iterator<Item = &'a String>,
    place: &str,
    notes: &mut Report,
) {
    for name in required {
        let message = format!("requires {name}, which is not described");
        notes.add_unless(properties.contains(name), place, message);
    }
}

fn check_all(properties: &Named<Field>, place: &str, notes: &mut Report) {
    for (name, field) in properties.iter() {
        let place = format!("{place}.{name}");
        notes.add_unless(is_name(name), &place, "is no name, write it as fullName");
        check_one(field, &place, notes);
    }
}

fn check_one(field: &Field, place: &str, notes: &mut Report) {
    if let Some(pattern) = &field.pattern
        && let Err(error) = read_pattern(pattern)
    {
        let last_line = error.to_string().lines().last().map(str::to_owned);
        let message = format!(
            "has a pattern that cannot be read: {}",
            last_line.unwrap_or_default()
        );
        notes.add(place, message);
    }
    if let Some(default) = &field.default {
        let is_fitting = field.kind.holds(default);
        notes.add_unless(is_fitting, place, "has a default of another kind");
    }
    check_required(&field.properties, field.required.iter(), place, notes);
    check_all(&field.properties, place, notes);
    match &field.items {
        Some(items) => check_one(items, &format!("{place}.items"), notes),
        None if field.kind == FieldKind::Array => {
            notes.add(place, "is a list and says nothing about what it holds");
        }
        None => {}
    }
}

/// Small letter first, then letters and digits.
pub(super) fn is_name(name: &str) -> bool {
    let mut rest = name.chars();
    let starts_small = rest.next().is_some_and(|one| one.is_ascii_lowercase());
    starts_small && rest.all(|one| one.is_ascii_alphanumeric())
}
