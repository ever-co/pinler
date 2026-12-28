// SPDX-License-Identifier: Apache-2.0
//! What a module says it can know about a person.

use std::collections::BTreeSet;

use ever_pinler_core::contract::{ContractRef, Nothing};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::name::DeclName;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::Date;

use crate::places::{filled, places_of};

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// The longest text of a fact, in characters.
pub const FACT_LENGTH: usize = 500;

/// What is wrong with a thing a field is about when the field has none.
pub const NOT_ABOUT: &str = "cannot be given for this field";

/// The longest label or phrase of a field and the longest label of a choice, in characters.
pub const LABEL_LENGTH: usize = 80;

/// The highest score.
pub const MOST_SCORE: i64 = 100;

/// Whether a field may stand in a text to the person.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum InText {
    /// Not at all: what we worked out about somebody, such as a score.
    Never,
    /// Only when an editor allows it for this text.
    Ask,
    /// Always: what the person said themselves.
    Yes,
}

/// One of the values a field can have.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct FieldChoice {
    /// What is stored, such as `on-hold`.
    pub value: String,
    /// What a person reads.
    pub label: String,
}

/// What kind of value a field holds.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FieldKind {
    /// A text of up to [`FACT_LENGTH`] characters.
    Text,
    /// A whole number.
    Number,
    /// Money, in cents, so there is no broken number to round.
    Cents,
    /// How well somebody fits, from 0 to [`MOST_SCORE`].
    Score,
    /// A day.
    Day,
    /// Yes or no.
    YesOrNo,
    /// One of these.
    Choice(Vec<FieldChoice>),
    /// The id of something, such as a campaign or a person of the team. Whoever declares the field knows its name.
    Id,
}

/// The value of a fact.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FactValue {
    /// A text.
    Text(String),
    /// A whole number, an amount in cents or a score.
    Number(i64),
    /// A day.
    Day(
        #[serde(with = "day")]
        #[schemars(with = "String", extend("format" = "date"))]
        Date,
    ),
    /// Yes or no.
    YesOrNo(bool),
    /// One of the choices of the field, or an id.
    Choice(String),
}

/// A field a module declares: `people.field@1`. The value says everything, so nobody is asked.
///
/// The module `people` keeps a fact only when some part declared its field, and a module writes only the fields it declared
/// itself. A module with fields says so with `.declares::<PersonField>()` in its manifest and `registrar.says(field)` for
/// each.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct PersonField {
    /// Its name, which begins with the id of the module, such as `subscribers.status`.
    pub name: DeclName,
    /// What a person reads, as it stands within a sentence, such as `country` or `last mail`. A page begins it with a
    /// capital letter.
    pub label: String,
    /// How a rule says that somebody has a value, for a field that does not read well as "whose country is Germany". It
    /// goes on from "People" and holds the places `{value}` and `{about}`, such as `with the tag {value}` or
    /// `who are {value} to {about}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phrase: Option<String>,
    /// What it holds.
    pub kind: FieldKind,
    /// Whether each value is about something, such as an audience or a product, so that a person can have one for each. A
    /// rule and a fact name what it is about only for such a field.
    #[serde(default)]
    pub has_about: bool,
    /// Whether it may stand in a text to the person.
    pub in_text: InText,
}

impl Declaration for PersonField {
    const DECLARATION: ContractRef = ContractRef::from_static("people.field", 1);
    type Asked = Nothing;
    type Answer = Nothing;

    fn name(&self) -> &DeclName {
        &self.name
    }

    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if !is_a_label(&self.label) {
            problems.push(format!("its label needs 1 to {LABEL_LENGTH} characters"));
        }
        problems.extend(self.problem_of_its_phrase());
        problems.extend(self.problem_of_its_choices());
        problems
    }
}

/// Whether a person can read it: some words, and not too many.
fn is_a_label(label: &str) -> bool {
    !label.trim().is_empty() && label.chars().count() <= LABEL_LENGTH
}

impl PersonField {
    /// The phrase of the field with this value and what it is about, or nothing when it has no phrase.
    #[must_use]
    pub fn phrase_with(&self, value: &str, about: Option<&str>) -> Option<String> {
        let phrase = self.phrase.as_deref()?;
        let what = |place: &str| match place {
            "value" => Some(value.to_owned()),
            "about" => Some(about.unwrap_or("anything").to_owned()),
            _ => None,
        };
        Some(filled(phrase, what))
    }

    fn problem_of_its_phrase(&self) -> Option<String> {
        let phrase = self.phrase.as_deref()?;
        if !is_a_label(phrase) {
            return Some(format!("its phrase needs 1 to {LABEL_LENGTH} characters"));
        }
        let Some(places) = places_of(phrase) else {
            return Some("its phrase has a bracket without the other one".to_owned());
        };
        let mut each = places.iter();
        if let Some(place) = each.find(|place| !matches!(**place, "value" | "about")) {
            return Some(format!(
                "its phrase has the place {{{place}}}, and only {{value}} and {{about}} are filled"
            ));
        }
        let needs_a_value = self.kind != FieldKind::YesOrNo;
        if needs_a_value && !places.contains(&"value") {
            return Some("its phrase leaves out {value}".to_owned());
        }
        match (self.has_about, places.contains(&"about")) {
            (true, false) => {
                Some("it is about something, and its phrase leaves out {about}".to_owned())
            }
            (false, true) => Some("its phrase has {about}, and it is about nothing".to_owned()),
            _ => None,
        }
    }

    fn problem_of_its_choices(&self) -> Option<String> {
        let FieldKind::Choice(choices) = &self.kind else {
            return None;
        };
        if choices.is_empty() {
            return Some("it has no choices".to_owned());
        }
        let mut values = BTreeSet::new();
        for choice in choices {
            if !is_a_label(&choice.value) || !is_a_label(&choice.label) {
                return Some(format!(
                    "a choice needs a value and a label of 1 to {LABEL_LENGTH} characters"
                ));
            }
            if !values.insert(&choice.value) {
                return Some(format!("its choice {} is there twice", choice.value));
            }
        }
        None
    }

    /// What is wrong with a value for this field, in words that go on from its name, or nothing.
    #[must_use]
    pub fn refuses(&self, value: &FactValue) -> Option<String> {
        if !self.holds(value) {
            return Some(format!("must be {}", self.kind.words()));
        }
        match (&self.kind, value) {
            (_, FactValue::Text(text) | FactValue::Choice(text))
                if text.chars().count() > FACT_LENGTH =>
            {
                Some(format!("must be at most {FACT_LENGTH} characters"))
            }
            (FieldKind::Choice(choices), FactValue::Choice(chosen))
                if choices.iter().all(|one| one.value != *chosen) =>
            {
                Some("must be one of its choices".to_owned())
            }
            (FieldKind::Score, FactValue::Number(score)) if !(0..=MOST_SCORE).contains(score) => {
                Some(format!("must be from 0 to {MOST_SCORE}"))
            }
            _ => None,
        }
    }

    /// Whether the value is of the kind of this field.
    const fn holds(&self, value: &FactValue) -> bool {
        match self.kind {
            FieldKind::Text => matches!(value, FactValue::Text(_)),
            FieldKind::Number | FieldKind::Cents | FieldKind::Score => {
                matches!(value, FactValue::Number(_))
            }
            FieldKind::Day => matches!(value, FactValue::Day(_)),
            FieldKind::YesOrNo => matches!(value, FactValue::YesOrNo(_)),
            FieldKind::Choice(_) | FieldKind::Id => matches!(value, FactValue::Choice(_)),
        }
    }
}

impl FieldKind {
    /// What a value of this kind is, in words.
    const fn words(&self) -> &'static str {
        match self {
            Self::Text => "a text",
            Self::Number => "a whole number",
            Self::Cents => "an amount in cents",
            Self::Score => "a whole number from 0 to 100",
            Self::Day => "a day",
            Self::YesOrNo => "yes or no",
            Self::Choice(_) => "one of its choices",
            Self::Id => "an id",
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::date;

    use super::*;

    fn field(kind: FieldKind) -> PersonField {
        PersonField {
            name: DeclName::from_static("scoring.score"),
            label: "score".to_owned(),
            phrase: None,
            kind,
            has_about: false,
            in_text: InText::Never,
        }
    }

    fn text(text: &str) -> FactValue {
        FactValue::Text(text.to_owned())
    }

    fn choice(value: &str) -> FactValue {
        FactValue::Choice(value.to_owned())
    }

    fn states() -> FieldKind {
        let one = |value: &str, label: &str| FieldChoice {
            value: value.to_owned(),
            label: label.to_owned(),
        };
        FieldKind::Choice(vec![one("open", "Open"), one("won", "Won")])
    }

    #[test]
    fn a_value_fits_the_kind_of_its_field() {
        let longest = "é".repeat(FACT_LENGTH);
        for (kind, value) in [
            (FieldKind::Text, text(&longest)),
            (FieldKind::Number, FactValue::Number(-3)),
            (FieldKind::Cents, FactValue::Number(1_999)),
            (FieldKind::Score, FactValue::Number(100)),
            (FieldKind::Day, FactValue::Day(date!(2026 - 12 - 01))),
            (FieldKind::YesOrNo, FactValue::YesOrNo(false)),
            (states(), choice("won")),
            (FieldKind::Id, choice("0198f2c4")),
        ] {
            assert_eq!(field(kind.clone()).refuses(&value), None, "{kind:?}");
        }
    }

    #[test]
    fn a_value_that_does_not_fit_is_told_what_is_wanted() {
        let too_long = "é".repeat(FACT_LENGTH + 1);
        for (kind, value, wanted) in [
            (
                FieldKind::Text,
                text(&too_long),
                "must be at most 500 characters",
            ),
            (
                FieldKind::Id,
                choice(&too_long),
                "must be at most 500 characters",
            ),
            (FieldKind::Text, FactValue::Number(1), "must be a text"),
            (FieldKind::Number, text("1"), "must be a whole number"),
            (
                FieldKind::Cents,
                text("19.99"),
                "must be an amount in cents",
            ),
            (
                FieldKind::Score,
                FactValue::Number(101),
                "must be from 0 to 100",
            ),
            (
                FieldKind::Score,
                FactValue::Number(-1),
                "must be from 0 to 100",
            ),
            (
                FieldKind::Score,
                text("high"),
                "must be a whole number from 0 to 100",
            ),
            (FieldKind::Day, text("2026-12-01"), "must be a day"),
            (FieldKind::YesOrNo, text("yes"), "must be yes or no"),
            (states(), choice("lost"), "must be one of its choices"),
            (states(), text("won"), "must be one of its choices"),
            (FieldKind::Id, text("0198f2c4"), "must be an id"),
        ] {
            let refused = field(kind.clone()).refuses(&value);
            assert_eq!(refused.as_deref(), Some(wanted), "{kind:?}");
        }
    }

    #[test]
    fn a_field_is_declared_and_says_what_contradicts_itself() {
        assert_eq!(PersonField::DECLARATION.to_string(), "people.field@1");
        let with = |change: fn(&mut PersonField)| {
            let mut field = field(FieldKind::Text);
            change(&mut field);
            field.problems()
        };
        assert_eq!(with(|_| {}), [] as [&str; 0]);
        assert_eq!(field(states()).problems(), [] as [&str; 0]);
        let phrase = |phrase: &str, kind| PersonField {
            phrase: Some(phrase.to_owned()),
            ..field(kind)
        };
        let about = |words: &str| PersonField {
            has_about: true,
            ..phrase(words, FieldKind::Text)
        };
        let fine = about("who are {value} to {about}");
        assert_eq!(fine.problems(), [] as [&str; 0]);
        let without_a_phrase = PersonField {
            phrase: None,
            ..fine
        };
        assert_eq!(without_a_phrase.problems(), [] as [&str; 0]);
        let on_trial = phrase("on a trial", FieldKind::YesOrNo);
        assert_eq!(on_trial.problems(), [] as [&str; 0]);

        let twice = |field: &mut PersonField| {
            let state = FieldChoice {
                value: "open".to_owned(),
                label: "Open".to_owned(),
            };
            field.kind = FieldKind::Choice(vec![state.clone(), state]);
        };
        let table = [
            (
                with(|one| one.label = " ".to_owned()),
                "its label needs 1 to 80 characters",
            ),
            (
                with(|one| one.label = "é".repeat(81)),
                "its label needs 1 to 80 characters",
            ),
            (
                with(|one| one.phrase = Some(String::new())),
                "its phrase needs 1 to 80 characters",
            ),
            (
                phrase("with {value", FieldKind::Text).problems(),
                "its phrase has a bracket without the other one",
            ),
            (
                phrase("with {value} at {time}", FieldKind::Text).problems(),
                "its phrase has the place {time}, and only {value} and {about} are filled",
            ),
            (
                phrase("on a trial", FieldKind::Text).problems(),
                "its phrase leaves out {value}",
            ),
            (
                about("who are {value}").problems(),
                "it is about something, and its phrase leaves out {about}",
            ),
            (
                phrase("who are {value} to {about}", FieldKind::Text).problems(),
                "its phrase has {about}, and it is about nothing",
            ),
            (
                with(|one| one.kind = FieldKind::Choice(Vec::new())),
                "it has no choices",
            ),
            (with(twice), "its choice open is there twice"),
        ];
        for (problems, expected) in table {
            assert_eq!(problems, [expected]);
        }
    }

    #[test]
    fn a_phrase_is_filled_in_one_go() {
        let plain = field(FieldKind::Text);
        assert_eq!(plain.phrase_with("invited", None), None);
        let invited = PersonField {
            phrase: Some("who are {value} to {about}".to_owned()),
            has_about: true,
            ..plain
        };
        let said = invited.phrase_with("\"{about}\"", Some("Spring"));
        assert_eq!(said.as_deref(), Some("who are \"{about}\" to Spring"));
        let said = invited.phrase_with("invited", None);
        assert_eq!(said.as_deref(), Some("who are invited to anything"));
    }

    #[test]
    fn a_day_is_written_as_a_day() {
        let value = FactValue::Day(date!(2026 - 12 - 01));
        let written = serde_json::to_value(&value).expect("JSON");
        assert_eq!(written, json!({ "day": "2026-12-01" }));
        let read: FactValue = serde_json::from_value(written).expect("a day");
        assert_eq!(read, value);
    }
}
