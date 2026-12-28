// SPDX-License-Identifier: Apache-2.0
//! The rule that says which people belong together: a segment, a condition of an automation, the people of a campaign.
//!
//! Here stand its form and its limits. Whether its fields exist, its words and its answer about a person are the work of
//! the library that reads the declared fields.

use ever_pinler_core::name::DeclName;
use ever_pinler_core::problem::{FieldProblem, Problem};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::Date;
use uuid::Uuid;

use crate::check::Wrong;
use crate::field::FieldKind;
use crate::refusals::check_rule;

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// How many groups may stand in each other.
pub const MAX_LEVELS: usize = 4;

/// How many conditions a rule holds at most.
pub const MAX_CONDITIONS: usize = 50;

/// How many values one condition names at most.
pub const MAX_VALUES: usize = 100;

/// The longest text in a condition, in characters.
pub const VALUE_LENGTH: usize = 200;

/// How many days back a condition asks at most.
pub const MOST_DAYS: u32 = 3_650;

/// How large a rule is at most, as JSON.
pub const RULE_KILOBYTES: usize = 32;

/// Which people belong together.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Rule {
    /// Whoever fits every one of these.
    All(Vec<Rule>),
    /// Whoever fits at least one of these.
    Any(Vec<Rule>),
    /// Whoever does not fit this.
    Not(Box<Rule>),
    /// Whoever this holds for.
    Where(Condition),
}

/// One question about a person.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Condition {
    /// The field it asks.
    pub field: DeclName,
    /// What the field is about, when it [has something](crate::PersonField::has_about), such as one for each product.
    /// Without it every one counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<Uuid>,
    /// What has to be so.
    pub test: RuleTest,
}

/// What has to be so. A value that is not known fails every test but [`RuleTest::NotKnown`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RuleTest {
    /// A text is this one.
    Is(String),
    /// A text is one of these.
    IsOneOf(Vec<String>),
    /// A text has this in it.
    Contains(String),
    /// A text starts with this.
    StartsWith(String),
    /// A choice, a tag or an id is one of these.
    AnyOf(Vec<String>),
    /// There is a choice, a tag or an id, and none of them is one of these.
    NoneOf(Vec<String>),
    /// A number is this one.
    Equals(i64),
    /// A number is more than this.
    MoreThan(i64),
    /// A number is less than this.
    LessThan(i64),
    /// A day lies before this one.
    Before(
        #[serde(with = "day")]
        #[schemars(with = "String", extend("format" = "date"))]
        Date,
    ),
    /// A day lies after this one.
    After(
        #[serde(with = "day")]
        #[schemars(with = "String", extend("format" = "date"))]
        Date,
    ),
    /// A day lies in the last so many days, today with them. One that is still to come does not.
    InLastDays(u32),
    /// There is a day, and none of them lies in that time.
    NotInLastDays(u32),
    /// The answer is yes, or it is no.
    IsYes(bool),
    /// Something is known.
    Known,
    /// Nothing is known.
    NotKnown,
}

/// A condition with its place in the rule, such as `rule.all.0.where`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedCondition<'a> {
    /// Where it stands.
    pub place: String,
    /// The condition.
    pub condition: &'a Condition,
}

/// What a walk through a rule found.
#[derive(Default)]
struct Seen<'a> {
    conditions: Vec<PlacedCondition<'a>>,
    wrong: Wrong,
}

impl Rule {
    /// Its conditions from the first to the last, each with its place. What stands deeper than [`MAX_LEVELS`] is left out.
    #[must_use]
    pub fn conditions(&self) -> Vec<PlacedCondition<'_>> {
        self.seen().conditions
    }

    /// Everything that breaks a limit. The library adds what is wrong with the fields.
    #[must_use]
    pub fn problems(&self) -> Vec<FieldProblem> {
        let Seen {
            conditions,
            mut wrong,
        } = self.seen();
        if conditions.len() > MAX_CONDITIONS {
            wrong.add(
                "rule",
                format!("may hold at most {MAX_CONDITIONS} conditions"),
            );
        }
        for PlacedCondition { place, condition } in conditions {
            if let Some(why) = condition.test.problem() {
                wrong.add(&format!("{place}.test"), why);
            }
        }
        let is_small = |json: Vec<u8>| json.len() <= RULE_KILOBYTES * 1024;
        if !serde_json::to_vec(self).is_ok_and(is_small) {
            wrong.add("rule", format!("may hold at most {RULE_KILOBYTES} KB"));
        }
        wrong.into_problems()
    }

    /// Refuses a rule that breaks a limit.
    pub fn check(&self) -> Result<(), Problem> {
        let problems = self.problems();
        if problems.is_empty() {
            return Ok(());
        }
        Err(check_rule(problems))
    }

    fn seen(&self) -> Seen<'_> {
        let mut seen = Seen::default();
        self.walk("rule", 0, &mut seen);
        seen
    }

    fn walk<'a>(&'a self, place: &str, level: usize, seen: &mut Seen<'a>) {
        let (place, parts) = match self {
            Self::Where(condition) => {
                let place = format!("{place}.where");
                seen.conditions.push(PlacedCondition { place, condition });
                return;
            }
            Self::Not(part) => (format!("{place}.not"), vec![(String::new(), &**part)]),
            Self::All(parts) => (format!("{place}.all"), numbered(parts)),
            Self::Any(parts) => (format!("{place}.any"), numbered(parts)),
        };
        if level == MAX_LEVELS {
            let sentence = format!("may nest at most {MAX_LEVELS} levels");
            seen.wrong.add(&place, sentence);
            return;
        }
        if parts.is_empty() {
            seen.wrong.add(&place, "needs at least one condition");
        }
        for (number, part) in parts {
            part.walk(&format!("{place}{number}"), level + 1, seen);
        }
    }
}

fn numbered(parts: &[Rule]) -> Vec<(String, &Rule)> {
    let parts = parts.iter().enumerate();
    parts
        .map(|(index, part)| (format!(".{index}"), part))
        .collect()
}

impl RuleTest {
    /// Whether a field of this kind can be asked so.
    #[must_use]
    pub const fn fits(&self, kind: &FieldKind) -> bool {
        match self {
            Self::Is(_) | Self::IsOneOf(_) | Self::Contains(_) | Self::StartsWith(_) => {
                matches!(kind, FieldKind::Text)
            }
            Self::AnyOf(_) | Self::NoneOf(_) => {
                matches!(kind, FieldKind::Choice(_) | FieldKind::Id)
            }
            Self::Equals(_) | Self::MoreThan(_) | Self::LessThan(_) => {
                matches!(
                    kind,
                    FieldKind::Number | FieldKind::Cents | FieldKind::Score
                )
            }
            Self::Before(_) | Self::After(_) | Self::InLastDays(_) | Self::NotInLastDays(_) => {
                matches!(kind, FieldKind::Day)
            }
            Self::IsYes(_) => matches!(kind, FieldKind::YesOrNo),
            Self::Known | Self::NotKnown => true,
        }
    }

    fn problem(&self) -> Option<String> {
        match self {
            Self::Is(text) | Self::Contains(text) | Self::StartsWith(text) => problem_of(text),
            Self::IsOneOf(values) | Self::AnyOf(values) | Self::NoneOf(values) => {
                if values.is_empty() {
                    return Some("needs at least one value".to_owned());
                }
                if values.len() > MAX_VALUES {
                    return Some(format!("may hold at most {MAX_VALUES} values"));
                }
                values.iter().find_map(|value| problem_of(value))
            }
            Self::InLastDays(days) | Self::NotInLastDays(days) => {
                let is_right = (1..=MOST_DAYS).contains(days);
                (!is_right).then(|| "must be from 1 to 3,650 days".to_owned())
            }
            _ => None,
        }
    }
}

fn problem_of(text: &str) -> Option<String> {
    if text.trim().is_empty() {
        return Some("must not be empty".to_owned());
    }
    let is_long = text.chars().count() > VALUE_LENGTH;
    is_long.then(|| format!("must be at most {VALUE_LENGTH} characters"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::date;

    use super::*;
    use crate::field::FieldChoice;

    fn wherever(test: RuleTest) -> Rule {
        Rule::Where(Condition {
            field: DeclName::from_static("people.country"),
            about: None,
            test,
        })
    }

    fn known() -> Rule {
        wherever(RuleTest::Known)
    }

    /// A condition in this many groups.
    fn nested(levels: usize) -> Rule {
        (0..levels).fold(known(), |inner, level| match level % 3 {
            0 => Rule::Not(Box::new(inner)),
            1 => Rule::All(vec![inner]),
            _ => Rule::Any(vec![known(), inner]),
        })
    }

    fn said(rule: &Rule) -> Vec<(String, String)> {
        let Err(refused) = rule.check() else {
            return Vec::new();
        };
        assert_eq!((refused.status, &*refused.code), (400, "validation_failed"));
        assert_eq!(refused.message, "Check the rule.");
        let errors = refused.errors.into_iter();
        errors.map(|one| (one.path, one.message)).collect()
    }

    fn one(place: &str, sentence: &str) -> Vec<(String, String)> {
        vec![(place.to_owned(), sentence.to_owned())]
    }

    #[test]
    fn a_rule_at_every_limit_is_taken() {
        let words = vec!["é".repeat(VALUE_LENGTH); 60];
        for rule in [
            nested(MAX_LEVELS),
            Rule::All(vec![known(); MAX_CONDITIONS]),
            wherever(RuleTest::AnyOf(vec!["DE".to_owned(); MAX_VALUES])),
            wherever(RuleTest::IsOneOf(words)),
            wherever(RuleTest::InLastDays(MOST_DAYS)),
        ] {
            assert_eq!(said(&rule), [] as [(String, String); 0]);
        }
    }

    #[test]
    fn each_broken_limit_is_said_at_its_place() {
        let place = "rule.all.0.not.any.1.all.0.not";
        let sentence = "may nest at most 4 levels";
        assert_eq!(said(&nested(MAX_LEVELS + 1)), one(place, sentence));
        let many = Rule::All(vec![known(); MAX_CONDITIONS + 1]);
        assert_eq!(said(&many), one("rule", "may hold at most 50 conditions"));
        let empty = Rule::All(vec![known(), Rule::Any(Vec::new())]);
        assert_eq!(
            said(&empty),
            one("rule.all.1.any", "needs at least one condition")
        );
    }

    #[test]
    fn a_value_is_neither_empty_nor_too_long() {
        let too_long = "é".repeat(VALUE_LENGTH + 1);
        let texts = |text: &str| {
            let one = || text.to_owned();
            [
                RuleTest::Is(one()),
                RuleTest::Contains(one()),
                RuleTest::StartsWith(one()),
                RuleTest::IsOneOf(vec!["DE".to_owned(), one()]),
                RuleTest::AnyOf(vec!["DE".to_owned(), one()]),
                RuleTest::NoneOf(vec![one()]),
            ]
        };
        let mut wrong: Vec<(RuleTest, &str)> = Vec::new();
        wrong.extend(texts(&too_long).map(|test| (test, "must be at most 200 characters")));
        wrong.extend(texts("  ").map(|test| (test, "must not be empty")));
        let many = vec!["DE".to_owned(); MAX_VALUES + 1];
        wrong.push((RuleTest::AnyOf(many), "may hold at most 100 values"));
        wrong.push((RuleTest::NoneOf(Vec::new()), "needs at least one value"));
        for days in [0, MOST_DAYS + 1] {
            wrong.push((RuleTest::InLastDays(days), "must be from 1 to 3,650 days"));
            wrong.push((
                RuleTest::NotInLastDays(days),
                "must be from 1 to 3,650 days",
            ));
        }
        for (test, sentence) in wrong {
            let rule = Rule::Not(Box::new(wherever(test.clone())));
            assert_eq!(
                said(&rule),
                one("rule.not.where.test", sentence),
                "{test:?}"
            );
        }
    }

    #[test]
    fn a_rule_has_a_size() {
        let values = vec!["a".repeat(VALUE_LENGTH); MAX_VALUES];
        let large = Rule::Any(vec![wherever(RuleTest::AnyOf(values)); 2]);
        assert_eq!(said(&large), one("rule", "may hold at most 32 KB"));
    }

    #[test]
    fn every_condition_is_given_with_its_place() {
        let rule = Rule::All(vec![known(), Rule::Not(Box::new(nested(2)))]);
        let conditions = rule.conditions();
        let places: Vec<&str> = conditions.iter().map(|one| one.place.as_str()).collect();
        assert_eq!(
            places,
            ["rule.all.0.where", "rule.all.1.not.all.0.not.where"]
        );
    }

    #[test]
    fn a_test_fits_the_kinds_the_table_names() {
        let day = date!(2026 - 12 - 01);
        let word = || "DE".to_owned();
        let groups = [
            vec![
                RuleTest::Is(word()),
                RuleTest::IsOneOf(vec![word()]),
                RuleTest::Contains(word()),
                RuleTest::StartsWith(word()),
            ],
            vec![
                RuleTest::AnyOf(vec![word()]),
                RuleTest::NoneOf(vec![word()]),
            ],
            vec![
                RuleTest::Equals(1),
                RuleTest::MoreThan(1),
                RuleTest::LessThan(1),
            ],
            vec![
                RuleTest::Before(day),
                RuleTest::After(day),
                RuleTest::InLastDays(7),
                RuleTest::NotInLastDays(7),
            ],
            vec![RuleTest::IsYes(false)],
        ];
        let choices = FieldKind::Choice(vec![FieldChoice {
            value: "open".to_owned(),
            label: "Open".to_owned(),
        }]);
        for (kind, own) in [
            (FieldKind::Text, 0),
            (choices, 1),
            (FieldKind::Id, 1),
            (FieldKind::Number, 2),
            (FieldKind::Cents, 2),
            (FieldKind::Score, 2),
            (FieldKind::Day, 3),
            (FieldKind::YesOrNo, 4),
        ] {
            for (group, tests) in groups.iter().enumerate() {
                for test in tests {
                    assert_eq!(test.fits(&kind), group == own, "{test:?} of {kind:?}");
                }
            }
            assert!(RuleTest::Known.fits(&kind) && RuleTest::NotKnown.fits(&kind));
        }
        let single: usize = groups.iter().map(Vec::len).sum();
        assert_eq!(single + 2, 16);
    }

    #[test]
    fn a_rule_reads_like_a_sentence() {
        let rule = Rule::All(vec![
            wherever(RuleTest::AnyOf(vec!["DE".to_owned(), "AT".to_owned()])),
            Rule::Not(Box::new(wherever(RuleTest::Before(date!(2026 - 12 - 01))))),
        ]);
        let written = serde_json::to_value(&rule).expect("JSON");
        let field = "people.country";
        let expected = json!({ "all": [
            { "where": { "field": field, "test": { "any-of": ["DE", "AT"] } } },
            { "not": { "where": { "field": field, "test": { "before": "2026-12-01" } } } },
        ] });
        assert_eq!(written, expected);
        let read: Rule = serde_json::from_value(written).expect("a rule");
        assert_eq!(read, rule);
    }
}
