// SPDX-License-Identifier: Apache-2.0
//! A rule that is known to hold together.

use std::collections::BTreeSet;

use ever_pinler_core::name::DeclName;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_people_api::{
    Condition, FieldKind, NOT_ABOUT, PersonField, PlacedCondition, Rule, RuleTest, check_rule,
    field_not_available, field_not_countable,
};
use uuid::Uuid;

use crate::fields::Fields;

/// A condition with the field it asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asked<'a> {
    /// The field.
    pub field: &'a PersonField,
    /// What the field is about, for one that has something. Without it every one counts.
    pub about: Option<Uuid>,
    /// What has to be so. It fits the kind of the field.
    pub test: &'a RuleTest,
}

/// A rule in which every field exists and every test fits its field. Only [`check`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedRule<'a> {
    pub(crate) rule: &'a Rule,
    pub(crate) tree: Tree<'a>,
    pub(crate) fields: &'a Fields,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Tree<'a> {
    All(Vec<Tree<'a>>),
    Any(Vec<Tree<'a>>),
    Not(Box<Tree<'a>>),
    Where(Asked<'a>),
}

/// Says everything that is wrong with a rule at once: its limits, fields nobody declares, tests that do not fit, choices
/// that do not exist, and something the field is about when it has none. A rule that is right and asks a part that is off is
/// refused with the words of that field.
pub fn check<'a>(rule: &'a Rule, fields: &'a Fields) -> Result<CheckedRule<'a>, Problem> {
    let mut problems = rule.problems();
    let conditions = rule.conditions();
    problems.extend(conditions.iter().flat_map(|one| problems_with(one, fields)));
    if !problems.is_empty() {
        return Err(check_rule(problems));
    }
    let mut names = conditions.iter().map(|one| &one.condition.field);
    let off = names.find(|name| fields.is_off(name));
    if let Some(field) = off.and_then(|name| fields.named(name)) {
        return Err(field_not_available(&field.label));
    }
    let tree = resolved(rule, fields)?;
    Ok(CheckedRule { rule, tree, fields })
}

fn problems_with(placed: &PlacedCondition<'_>, fields: &Fields) -> Vec<FieldProblem> {
    let PlacedCondition { place, condition } = placed;
    let Some(field) = fields.named(&condition.field) else {
        return vec![unknown(format!("{place}.field"), &condition.field)];
    };
    let is_about_nothing = condition.about.is_some() && !field.has_about;
    let about = is_about_nothing.then(|| (format!("{place}.about"), NOT_ABOUT));
    let own = fields.own(&condition.field);
    let is_not_answered = own.is_some_and(|own| !own.field.answers(&condition.test));
    let test = if is_not_answered {
        Some(NOT_THIS_WAY)
    } else {
        wrong_test(&condition.test, &field.kind)
    };
    let test = test.map(|sentence| (format!("{place}.test"), sentence));
    let found = about.into_iter().chain(test);
    let found = found.map(|(path, sentence)| FieldProblem {
        path,
        message: sentence.to_owned(),
    });
    found.collect()
}

const NOT_THIS_WAY: &str = "cannot be compared this way";

fn wrong_test(test: &RuleTest, kind: &FieldKind) -> Option<&'static str> {
    if !test.fits(kind) {
        return Some(NOT_THIS_WAY);
    }
    let (FieldKind::Choice(choices), RuleTest::AnyOf(named) | RuleTest::NoneOf(named)) =
        (kind, test)
    else {
        return None;
    };
    let is_there = |name: &String| choices.iter().any(|one| one.value == *name);
    (!named.iter().all(is_there)).then_some("must be one of its choices")
}

fn unknown(path: String, name: &DeclName) -> FieldProblem {
    let message = format!("names a field that does not exist: {name}");
    FieldProblem { path, message }
}

fn resolved<'a>(rule: &'a Rule, fields: &'a Fields) -> Result<Tree<'a>, Problem> {
    Ok(match rule {
        Rule::All(parts) => Tree::All(each(parts, fields)?),
        Rule::Any(parts) => Tree::Any(each(parts, fields)?),
        Rule::Not(part) => Tree::Not(Box::new(resolved(part, fields)?)),
        Rule::Where(condition) => Tree::Where(asked(condition, fields)?),
    })
}

fn each<'a>(parts: &'a [Rule], fields: &'a Fields) -> Result<Vec<Tree<'a>>, Problem> {
    parts.iter().map(|part| resolved(part, fields)).collect()
}

fn asked<'a>(condition: &'a Condition, fields: &'a Fields) -> Result<Asked<'a>, Problem> {
    let Condition { field, about, test } = condition;
    let Some(known) = fields.named(field) else {
        return Err(check_rule(vec![unknown("rule".to_owned(), field)]));
    };
    Ok(Asked {
        field: known,
        about: *about,
        test,
    })
}

impl<'a> CheckedRule<'a> {
    /// Its conditions from the first to the last.
    #[must_use]
    pub fn conditions(&self) -> Vec<Asked<'a>> {
        let mut found = Vec::new();
        self.tree.collect(&mut found);
        found
    }

    /// The fields it asks, each once, by name.
    #[must_use]
    pub fn asks(&self) -> Vec<DeclName> {
        let conditions = self.conditions();
        let names: BTreeSet<&DeclName> = conditions.iter().map(|one| &one.field.name).collect();
        names.into_iter().cloned().collect()
    }

    /// Refuses a rule that can only be asked about people somebody has in hand, by the words of the field that is the
    /// reason. Whoever counts the people of a rule, lists them or fixes them asks this first.
    pub fn check_countable(&self) -> Result<(), Problem> {
        for Asked { field, .. } in self.conditions() {
            let own = self.fields.own(&field.name);
            if own.is_some_and(|own| !own.field.counts) {
                return Err(field_not_countable(&field.label));
            }
        }
        Ok(())
    }
}

impl<'a> Tree<'a> {
    fn collect(&self, found: &mut Vec<Asked<'a>>) {
        match self {
            Self::All(parts) | Self::Any(parts) => {
                for part in parts {
                    part.collect(found);
                }
            }
            Self::Not(part) => part.collect(found),
            Self::Where(asked) => found.push(*asked),
        }
    }
}
