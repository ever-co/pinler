// SPDX-License-Identifier: Apache-2.0
//! A rule as a sentence.

use ever_pinler_people_api::{FieldKind, PersonField, RuleTest};
use time::Date;
use uuid::Uuid;

use crate::checked::{Asked, CheckedRule, Tree};

/// Something only the part that declares a field can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Named<'a> {
    /// A value of the field: the id of a tag, of a campaign, of a person of the team.
    Value(&'a str),
    /// What the field is about, such as an audience.
    About(Uuid),
}

/// What stands where nobody knows a name any more.
const GONE: &str = "(deleted)";

/// Whoever says the names, with the parts of a sentence that need them.
struct Speaker<W>(W);

impl<'a> CheckedRule<'a> {
    /// What needs a name before the sentence can be said, each with its field. A caller looks the names up once.
    #[must_use]
    pub fn needs_names(&self) -> Vec<(&'a PersonField, Named<'a>)> {
        let mut needed = Vec::new();
        for Asked { field, about, test } in self.conditions() {
            needed.extend(about.map(|about| (field, Named::About(about))));
            if let (FieldKind::Id, RuleTest::AnyOf(values) | RuleTest::NoneOf(values)) =
                (&field.kind, test)
            {
                needed.extend(values.iter().map(|value| (field, Named::Value(value))));
            }
        }
        needed
    }

    /// The rule as a sentence without its full stop, such as "People whose country is Germany, except people with the tag
    /// customer". `words` gives the names of [`needs_names`](Self::needs_names).
    #[must_use]
    pub fn sentence<W>(&self, words: W) -> String
    where
        W: Fn(&PersonField, Named<'_>) -> Option<String>,
    {
        Speaker(words).whole(&self.tree)
    }
}

impl Asked<'_> {
    /// This condition alone, such as "whose country is Germany".
    #[must_use]
    pub fn words<W>(&self, words: W) -> String
    where
        W: Fn(&PersonField, Named<'_>) -> Option<String>,
    {
        Speaker(words).condition(self)
    }
}

impl<W: Fn(&PersonField, Named<'_>) -> Option<String>> Speaker<W> {
    fn whole(&self, tree: &Tree<'_>) -> String {
        let (said, but) = self.with_exceptions(tree);
        match (said, but) {
            (Some(said), None) => format!("People {said}"),
            (Some(said), Some(but)) => format!("People {said}, {but}"),
            (None, Some(but)) => format!("Everybody {but}"),
            (None, None) => "Everybody".to_owned(),
        }
    }

    /// What has to be so, and who is left out.
    fn with_exceptions(&self, tree: &Tree<'_>) -> (Option<String>, Option<String>) {
        let parts = match tree {
            Tree::Any(parts) if parts.len() > 1 => return (Some(self.joined(parts, " or ")), None),
            Tree::All(parts) | Tree::Any(parts) => parts.as_slice(),
            other => std::slice::from_ref(other),
        };
        let mut said = Vec::new();
        let mut but = Vec::new();
        for part in parts {
            match part {
                Tree::Not(inner) => but.push(format!("except people {}", self.within(inner))),
                other => said.push(self.within(other)),
            }
        }
        let joined = |parts: Vec<String>| (!parts.is_empty()).then(|| parts.join(" and "));
        (joined(said), joined(but))
    }

    fn joined(&self, parts: &[Tree<'_>], word: &str) -> String {
        let parts: Vec<String> = parts.iter().map(|part| self.within(part)).collect();
        parts.join(word)
    }

    /// A part inside another one. More than one condition stands in brackets, so that nobody reads it in two ways.
    fn within(&self, tree: &Tree<'_>) -> String {
        match tree {
            Tree::Where(asked) => self.condition(asked),
            Tree::Not(inner) => format!("who are not people {}", self.within(inner)),
            Tree::All(parts) | Tree::Any(parts) if parts.len() == 1 => {
                parts.iter().map(|part| self.within(part)).collect()
            }
            Tree::Any(parts) => format!("({})", self.joined(parts, " or ")),
            Tree::All(parts) => match self.with_exceptions(tree) {
                (Some(said), Some(but)) => format!("({said}, {but})"),
                _ => format!("({})", self.joined(parts, " and ")),
            },
        }
    }

    fn condition(&self, asked: &Asked<'_>) -> String {
        let field = asked.field;
        let about = asked
            .about
            .map(|about| self.name(field, Named::About(about)));
        if let Some(value) = self.equal_to(asked)
            && let Some(said) = field.phrase_with(&value, about.as_deref())
        {
            return said;
        }
        let label = about.map_or_else(
            || field.label.clone(),
            |about| format!("{} for {about}", field.label),
        );
        if let RuleTest::IsYes(is_yes) = asked.test {
            let answer = if *is_yes { "yes" } else { "no" };
            return format!("with {answer} for {label}");
        }
        format!("whose {label} {}", self.predicate(asked))
    }

    /// The value a phrase of the field is filled with, when the test asks whether somebody has it.
    fn equal_to(&self, asked: &Asked<'_>) -> Option<String> {
        match asked.test {
            RuleTest::Is(text) => Some(quoted(text)),
            RuleTest::IsOneOf(texts) => Some(one_of(texts.iter().map(|text| quoted(text)))),
            RuleTest::AnyOf(values) => Some(self.values(asked.field, values)),
            RuleTest::Equals(number) => Some(amount(&asked.field.kind, *number)),
            RuleTest::IsYes(true) => Some("yes".to_owned()),
            _ => None,
        }
    }

    fn predicate(&self, asked: &Asked<'_>) -> String {
        let number = |value: &i64| amount(&asked.field.kind, *value);
        match asked.test {
            RuleTest::Is(text) => format!("is {}", quoted(text)),
            RuleTest::IsOneOf(texts) => {
                format!("is {}", one_of(texts.iter().map(|text| quoted(text))))
            }
            RuleTest::Contains(text) => format!("contains {}", quoted(text)),
            RuleTest::StartsWith(text) => format!("starts with {}", quoted(text)),
            RuleTest::AnyOf(values) => format!("is {}", self.values(asked.field, values)),
            RuleTest::NoneOf(values) => {
                let words = if values.len() == 1 {
                    "is not"
                } else {
                    "is none of"
                };
                format!("{words} {}", self.values(asked.field, values))
            }
            RuleTest::Equals(value) => format!("is {}", number(value)),
            RuleTest::MoreThan(value) => format!("is more than {}", number(value)),
            RuleTest::LessThan(value) => format!("is less than {}", number(value)),
            RuleTest::Before(date) => format!("is before {}", day(*date)),
            RuleTest::After(date) => format!("is after {}", day(*date)),
            RuleTest::InLastDays(days) => format!("was in the last {}", days_of(*days)),
            RuleTest::NotInLastDays(days) => format!("was not in the last {}", days_of(*days)),
            RuleTest::IsYes(is_yes) => format!("is {}", if *is_yes { "yes" } else { "no" }),
            RuleTest::Known => "is known".to_owned(),
            RuleTest::NotKnown => "is not known".to_owned(),
        }
    }

    fn values(&self, field: &PersonField, values: &[String]) -> String {
        one_of(values.iter().map(|value| self.value(field, value)))
    }

    fn value(&self, field: &PersonField, value: &str) -> String {
        let FieldKind::Choice(choices) = &field.kind else {
            return self.name(field, Named::Value(value));
        };
        let chosen = choices.iter().find(|one| one.value == value);
        chosen.map_or_else(|| quoted(value), |one| one.label.clone())
    }

    fn name(&self, field: &PersonField, named: Named<'_>) -> String {
        self.0(field, named).unwrap_or_else(|| GONE.to_owned())
    }
}

fn quoted(text: &str) -> String {
    format!("\"{text}\"")
}

/// `A`, `A or B`, `A, B or C`.
fn one_of(words: impl Iterator<Item = String>) -> String {
    let mut words: Vec<String> = words.collect();
    let last = words.pop().unwrap_or_default();
    if words.is_empty() {
        return last;
    }
    format!("{} or {last}", words.join(", "))
}

fn days_of(days: u32) -> String {
    if days == 1 {
        return "day".to_owned();
    }
    format!("{} days", with_commas(u64::from(days)))
}

/// A day as `1 December 2026`.
fn day(date: Date) -> String {
    format!("{} {} {}", date.day(), date.month(), date.year())
}

fn amount(kind: &FieldKind, number: i64) -> String {
    let sign = if number < 0 { "-" } else { "" };
    let size = number.unsigned_abs();
    if matches!(kind, FieldKind::Cents) {
        return format!("{sign}{}.{:02}", with_commas(size / 100), size % 100);
    }
    format!("{sign}{}", with_commas(size))
}

fn with_commas(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}
