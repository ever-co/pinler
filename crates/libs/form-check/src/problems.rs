// SPDX-License-Identifier: Apache-2.0
//! What is wrong with the fields of a form, before anybody fills it in.

use std::collections::BTreeSet;

use ever_pinler_core::language::Language;
use ever_pinler_core::problem::FieldProblem;

use crate::field::{Choice, Field, GoesTo, HiddenValue, InLanguages, Kind, ShowWhen};
use crate::{HELP_LENGTH, LABEL_LENGTH, LINE_LENGTH, MOST_CHOICES, MOST_FIELDS};

/// How many audiences a form offers at most.
pub const MOST_AUDIENCES: usize = 3;

/// Words a form has not in one of its languages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingWords {
    /// The language.
    pub language: Language,
    /// Where they are missing, as the path of member names joined by dots, such as `fields.0.label`.
    pub path: String,
}

#[derive(Default)]
struct Wrong(Vec<FieldProblem>);

impl Wrong {
    fn add(&mut self, path: String, message: impl Into<String>) {
        let message = message.into();
        self.0.push(FieldProblem { path, message });
    }

    fn words(&mut self, path: &str, words: &InLanguages, most: usize) {
        for (language, text) in words {
            let count = text.chars().count();
            if count > most {
                let message = format!("must have at most {most} characters, and has {count}");
                self.add(format!("{path}.{language}"), message);
            }
        }
    }
}

/// What makes the fields no form, each with its place. Words that are missing in a language are no such problem: see
/// [`missing_words`].
#[must_use]
pub fn check_fields(fields: &[Field]) -> Vec<FieldProblem> {
    let mut wrong = Wrong::default();
    if fields.len() > MOST_FIELDS {
        let message = format!(
            "must be at most {MOST_FIELDS} fields, and are {}",
            fields.len()
        );
        wrong.add("fields".to_owned(), message);
        return wrong.0;
    }
    for (place, field) in fields.iter().enumerate() {
        let path = format!("fields.{place}");
        let before = fields.get(..place).unwrap_or_default();
        check_once(&mut wrong, &path, field, before);
        wrong.words(&format!("{path}.label"), &field.label, LABEL_LENGTH);
        wrong.words(&format!("{path}.help"), &field.help, HELP_LENGTH);
        check_kind(&mut wrong, &path, field);
        check_goes_to(&mut wrong, &path, field);
        if let Some(when) = &field.show_when {
            check_show_when(&mut wrong, &format!("{path}.show_when"), when, before);
        }
    }
    wrong.0
}

/// Whether somebody could join too many audiences, or one of them twice.
#[must_use]
pub fn offers_too_many_audiences(fields: &[Field]) -> bool {
    let offered = fields.iter().filter_map(|field| field.kind.audience());
    let offered: Vec<_> = offered.collect();
    let different: BTreeSet<_> = offered.iter().collect();
    offered.len() > MOST_AUDIENCES || different.len() < offered.len()
}

/// The labels a form has not in one of its languages, and the help it has in one language and not in another. The label of
/// a tick for news is the consent text of its audience, so none is missing here.
#[must_use]
pub fn missing_words(fields: &[Field], languages: &[Language]) -> Vec<MissingWords> {
    let mut missing = Vec::new();
    let mut look = |words: &InLanguages, path: &str| {
        let is_missing = |language: &&Language| {
            words
                .get(*language)
                .is_none_or(|text| text.trim().is_empty())
        };
        missing.extend(
            languages
                .iter()
                .filter(is_missing)
                .map(|language| MissingWords {
                    language: language.clone(),
                    path: path.to_owned(),
                }),
        );
    };
    for (place, field) in fields.iter().enumerate() {
        if !matches!(field.kind, Kind::Hidden { .. } | Kind::News { .. }) {
            look(&field.label, &format!("fields.{place}.label"));
        }
        if !field.help.is_empty() {
            look(&field.help, &format!("fields.{place}.help"));
        }
        for (number, choice) in field.kind.choices().iter().enumerate() {
            look(
                &choice.label,
                &format!("fields.{place}.choices.{number}.label"),
            );
        }
    }
    missing
}

/// How many fields nobody can leave empty.
#[must_use]
pub fn needed_count(fields: &[Field]) -> usize {
    fields.iter().filter(|field| field.needed).count()
}

fn check_once(wrong: &mut Wrong, path: &str, field: &Field, before: &[Field]) {
    if before.iter().any(|other| other.id == field.id) {
        wrong.add(format!("{path}.id"), "is the name of another field already");
    }
    let same_kind = |other: &Field| other.kind == field.kind;
    if field.kind.is_about_the_person() && before.iter().any(same_kind) {
        wrong.add(format!("{path}.kind"), "is asked for once in a form");
    }
}

fn check_kind(wrong: &mut Wrong, path: &str, field: &Field) {
    match &field.kind {
        Kind::Number { least, most }
            if least.zip(*most).is_some_and(|(least, most)| least > most) =>
        {
            wrong.add(
                format!("{path}.most"),
                "must not be below the lowest number",
            );
        }
        Kind::Day { from, until } if from.zip(*until).is_some_and(|(from, until)| from > until) => {
            wrong.add(format!("{path}.until"), "must not be before the first day");
        }
        Kind::ChooseOne { choices } => check_choices(wrong, path, choices),
        Kind::ChooseSeveral { choices, at_most } => {
            check_choices(wrong, path, choices);
            let is_wrong = |most: &u8| *most < 1 || usize::from(*most) > choices.len();
            if at_most.as_ref().is_some_and(is_wrong) {
                let message = "must be 1 or more, and not more than there are choices";
                wrong.add(format!("{path}.at_most"), message);
            }
        }
        Kind::News { .. } if field.needed => {
            let message = "Nobody has to join an audience to send a form.";
            wrong.add(format!("{path}.needed"), message);
        }
        Kind::News { .. } if !field.label.is_empty() => {
            let message = "The text beside the tick is the consent text of the audience.";
            wrong.add(format!("{path}.label"), message);
        }
        Kind::Hidden { value } => check_hidden(wrong, path, field, value),
        _ => {}
    }
}

fn check_choices(wrong: &mut Wrong, path: &str, choices: &[Choice]) {
    let count = choices.len();
    if count == 0 || count > MOST_CHOICES {
        let message = format!("must be 1 to {MOST_CHOICES} choices, and are {count}");
        wrong.add(format!("{path}.choices"), message);
        return;
    }
    for (place, choice) in choices.iter().enumerate() {
        let path = format!("{path}.choices.{place}");
        let mut before = choices.iter().take(place);
        if before.any(|other| other.id == choice.id) {
            wrong.add(
                format!("{path}.id"),
                "is the name of another choice already",
            );
        }
        wrong.words(&format!("{path}.label"), &choice.label, LABEL_LENGTH);
    }
}

fn check_hidden(wrong: &mut Wrong, path: &str, field: &Field, value: &HiddenValue) {
    if field.needed {
        let message = "Nobody can fill in a value they do not see.";
        wrong.add(format!("{path}.needed"), message);
    }
    if let HiddenValue::Fixed(text) = value {
        let count = text.chars().count();
        if text.trim().is_empty() || count > LINE_LENGTH || text.contains(char::is_control) {
            let message = format!("must be one line with 1 to {LINE_LENGTH} characters");
            wrong.add(format!("{path}.value"), message);
        }
    }
}

fn check_goes_to(wrong: &mut Wrong, path: &str, field: &Field) {
    let fits = match (&field.goes_to, &field.kind) {
        (GoesTo::Answer, _) => true,
        (GoesTo::Tags, kind) => !kind.choices().is_empty(),
        (GoesTo::OwnField(_), Kind::Hidden { .. } | Kind::News { .. }) => false,
        (GoesTo::OwnField(name), kind) => !name.is_empty() && !kind.is_about_the_person(),
    };
    if !fits {
        let message = "A value of this kind does not go there.";
        wrong.add(format!("{path}.goes_to"), message);
    }
}

fn check_show_when(wrong: &mut Wrong, path: &str, when: &ShowWhen, before: &[Field]) {
    let Some(field) = before.iter().find(|field| field.id == when.field) else {
        wrong.add(
            format!("{path}.field"),
            "must be a field that stands before this one",
        );
        return;
    };
    let is_tick = matches!(field.kind, Kind::YesNo | Kind::News { .. });
    let choices = field.kind.choices();
    match &when.choice {
        None if is_tick => {}
        Some(choice) if choices.iter().any(|one| one.id == *choice) => {}
        _ if !choices.is_empty() => {
            wrong.add(
                format!("{path}.choice"),
                "must be one of the choices of that field",
            );
        }
        Some(_) if is_tick => {
            wrong.add(format!("{path}.choice"), "is left out for a tick");
        }
        _ => wrong.add(
            format!("{path}.field"),
            "must be a field with choices or a tick",
        ),
    }
}
