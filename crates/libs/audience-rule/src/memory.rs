// SPDX-License-Identifier: Apache-2.0
//! One person in memory, asked by a rule. An automation asks this way.

use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::DeclName;
use ever_pinler_people_api::{Explained, ExplainedCondition, FactValue, PersonField, RuleTest};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use crate::backend::{Backend, answer, compared, compared_part, last_days};
use crate::checked::Asked;
use crate::own::AnsweredRule;
use crate::sentence::Named;

/// A value somebody has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownValue {
    /// Which field.
    pub field: DeclName,
    /// What it is about, when a person can have several.
    pub about: Option<Uuid>,
    /// The value.
    pub value: FactValue,
}

/// One person at one moment.
#[derive(Debug, Clone, Copy)]
pub struct OnePerson<'a> {
    /// Every id they have or had: the one of today, and those of everybody they were merged with.
    pub ids: &'a [ContactId],
    /// Everything that counts about them. A field with several values stands here several times.
    pub known: &'a [KnownValue],
    /// The moment "in the last 7 days" goes back from.
    pub now: OffsetDateTime,
}

impl Backend for OnePerson<'_> {
    type Part = bool;

    fn ask(&self, asked: &Asked<'_>) -> bool {
        let mut values = self.values_of(asked).peekable();
        let is_known = values.peek().is_some();
        match asked.test {
            RuleTest::Known => is_known,
            RuleTest::NotKnown => !is_known,
            RuleTest::NoneOf(named) => is_known && !values.any(|value| is_among(value, named)),
            RuleTest::NotInLastDays(days) => {
                let recent = RuleTest::InLastDays(*days);
                is_known && !values.any(|value| self.holds(&recent, value))
            }
            test => values.any(|value| self.holds(test, value)),
        }
    }

    fn held(&self, ids: &[ContactId]) -> bool {
        self.ids.iter().any(|id| ids.binary_search(id).is_ok())
    }

    fn all(&self, parts: Vec<bool>) -> bool {
        parts.into_iter().all(|part| part)
    }

    fn any(&self, parts: Vec<bool>) -> bool {
        parts.into_iter().any(|part| part)
    }

    fn not(&self, part: bool) -> bool {
        !part
    }
}

impl OnePerson<'_> {
    fn values_of(&self, asked: &Asked<'_>) -> impl Iterator<Item = &FactValue> {
        let Asked { field, about, .. } = *asked;
        let known = self.known.iter().filter(move |known| {
            let is_about_it = about.is_none() || known.about == about;
            known.field == field.name && is_about_it
        });
        known.map(|known| &known.value)
    }

    fn holds(&self, test: &RuleTest, value: &FactValue) -> bool {
        match value {
            FactValue::Text(words) => is_text(test, &compared(words)),
            FactValue::Number(number) => is_number(test, *number),
            FactValue::Day(day) => self.is_day(test, *day),
            FactValue::YesOrNo(answer) => *test == RuleTest::IsYes(*answer),
            FactValue::Choice(_) => {
                matches!(test, RuleTest::AnyOf(named) if is_among(value, named))
            }
        }
    }

    fn is_day(&self, test: &RuleTest, day: Date) -> bool {
        match test {
            RuleTest::Before(wanted) => day < *wanted,
            RuleTest::After(wanted) => day > *wanted,
            RuleTest::InLastDays(days) => {
                let (first, last) = last_days(self.now, *days);
                (first..=last).contains(&day)
            }
            _ => false,
        }
    }
}

const fn is_number(test: &RuleTest, number: i64) -> bool {
    match test {
        RuleTest::Equals(wanted) => number == *wanted,
        RuleTest::MoreThan(least) => number > *least,
        RuleTest::LessThan(most) => number < *most,
        _ => false,
    }
}

fn is_among(value: &FactValue, named: &[String]) -> bool {
    matches!(value, FactValue::Choice(chosen) if named.contains(chosen))
}

/// `words` are in their compared form already.
fn is_text(test: &RuleTest, words: &str) -> bool {
    match test {
        RuleTest::Is(wanted) => words == compared(wanted),
        RuleTest::IsOneOf(wanted) => wanted.iter().any(|one| words == compared(one)),
        RuleTest::Contains(part) => words.contains(&compared_part(part)),
        RuleTest::StartsWith(part) => words.starts_with(&compared_part(part)),
        _ => false,
    }
}

impl AnsweredRule<'_> {
    /// Whether somebody fits, with each condition in words and whether it holds.
    #[must_use]
    pub fn explain<W>(&self, person: &OnePerson<'_>, words: W) -> Explained
    where
        W: Fn(&PersonField, Named<'_>) -> Option<String>,
    {
        let placed = self.checked.rule.conditions().into_iter();
        let asked = self.checked.conditions().into_iter().zip(&self.conditions);
        let conditions = placed
            .zip(asked)
            .map(|(placed, (asked, node))| ExplainedCondition {
                place: placed.place,
                words: asked.words(&words),
                holds: answer(node, person),
            });
        Explained {
            fits: self.ask(person),
            conditions: conditions.collect(),
        }
    }
}
