// SPDX-License-Identifier: Apache-2.0
//! The functions of the written standard of JMESPath, and no others, so a file means the same for every reader.

use std::borrow::Cow;
use std::cmp::Ordering;

use serde_json::{Map, Number, Value};

use super::{
    Budget, ExpressionError, Node, Outcome, borrowed_or_null, is_same, list, null, weight,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Function {
    Abs,
    Avg,
    Ceil,
    Contains,
    EndsWith,
    Floor,
    Join,
    Keys,
    Length,
    Map,
    Max,
    MaxBy,
    Merge,
    Min,
    MinBy,
    NotNull,
    Reverse,
    Sort,
    SortBy,
    StartsWith,
    Sum,
    ToArray,
    ToNumber,
    ToString,
    Type,
    Values,
}

/// How many arguments a function takes, and which of them is an expression.
struct Takes {
    least: usize,
    most: usize,
    expression: Option<usize>,
}

const fn takes(count: usize) -> Takes {
    Takes {
        least: count,
        most: count,
        expression: None,
    }
}

const fn any_number() -> Takes {
    Takes {
        least: 1,
        most: usize::MAX,
        expression: None,
    }
}

const fn with_expression(place: usize) -> Takes {
    Takes {
        least: 2,
        most: 2,
        expression: Some(place),
    }
}

/// In the order of the members of [`Function`].
const ALL: [(&str, Function, Takes); 26] = [
    ("abs", Function::Abs, takes(1)),
    ("avg", Function::Avg, takes(1)),
    ("ceil", Function::Ceil, takes(1)),
    ("contains", Function::Contains, takes(2)),
    ("ends_with", Function::EndsWith, takes(2)),
    ("floor", Function::Floor, takes(1)),
    ("join", Function::Join, takes(2)),
    ("keys", Function::Keys, takes(1)),
    ("length", Function::Length, takes(1)),
    ("map", Function::Map, with_expression(0)),
    ("max", Function::Max, takes(1)),
    ("max_by", Function::MaxBy, with_expression(1)),
    ("merge", Function::Merge, any_number()),
    ("min", Function::Min, takes(1)),
    ("min_by", Function::MinBy, with_expression(1)),
    ("not_null", Function::NotNull, any_number()),
    ("reverse", Function::Reverse, takes(1)),
    ("sort", Function::Sort, takes(1)),
    ("sort_by", Function::SortBy, with_expression(1)),
    ("starts_with", Function::StartsWith, takes(2)),
    ("sum", Function::Sum, takes(1)),
    ("to_array", Function::ToArray, takes(1)),
    ("to_number", Function::ToNumber, takes(1)),
    ("to_string", Function::ToString, takes(1)),
    ("type", Function::Type, takes(1)),
    ("values", Function::Values, takes(1)),
];

impl Function {
    /// The function of this name, when it can take these arguments.
    pub(super) fn named(name: &str, arguments: &[Node]) -> Result<Self, ExpressionError> {
        let refused = |log: String| Err(ExpressionError::NotValid(log));
        let Some((_, function, takes)) = ALL.iter().find(|(known, ..)| *known == name) else {
            return refused(format!("there is no function {name}"));
        };
        let count = arguments.len();
        if count < takes.least || count > takes.most {
            return refused(format!("{name} does not take {count} values"));
        }
        for (place, argument) in arguments.iter().enumerate() {
            let is_expression = matches!(argument, Node::Handed(_));
            let wants_expression = takes.expression == Some(place);
            if is_expression && !wants_expression {
                return refused(format!(
                    "value {} of {name} cannot be an expression after &",
                    place + 1
                ));
            }
            if wants_expression && !is_expression {
                return refused(format!(
                    "value {} of {name} must be an expression after &",
                    place + 1
                ));
            }
        }
        Ok(*function)
    }

    fn name(self) -> &'static str {
        let found = ALL.iter().find(|(_, function, _)| *function == self);
        found.map_or("", |(name, ..)| *name)
    }

    pub(super) fn ask<'a>(
        self,
        arguments: &'a [Node],
        data: &'a Value,
        work: &Budget,
    ) -> Outcome<'a> {
        match (self, arguments) {
            (Self::NotNull, all) => not_null(all, data, work),
            (Self::Merge, all) => self.merge(all, data, work),
            (Self::Map, [Node::Handed(each), entries]) => {
                let entries = entries.ask(data, work)?;
                let entries = self.entries(&entries)?.iter();
                let found = entries.map(|one| work.own(each.ask(one, work)?));
                Ok(list(found.collect::<Result<_, _>>()?))
            }
            (_, [entries, Node::Handed(by)]) => {
                let entries = entries.ask(data, work)?;
                self.by(self.entries(&entries)?, by, work)
            }
            (_, [one, other]) => {
                let one = one.ask(data, work)?;
                let other = other.ask(data, work)?;
                self.of_two(&one, &other, work)
            }
            (_, [one]) => self.of_one(one.ask(data, work)?, work),
            _ => Ok(null()),
        }
    }

    fn of_one<'a>(self, value: Cow<'a, Value>, work: &Budget) -> Outcome<'a> {
        work.spend(weight(&value))?;
        let answer = match self {
            Self::Abs => self.rounded(&value, f64::abs, i64::checked_abs)?,
            Self::Ceil => self.rounded(&value, f64::ceil, Some)?,
            Self::Floor => self.rounded(&value, f64::floor, Some)?,
            Self::Sum => sum(&self.numbers(&value)?),
            Self::Avg => average(&self.numbers(&value)?),
            Self::Max => self.extreme(&value, Ordering::Greater)?,
            Self::Min => self.extreme(&value, Ordering::Less)?,
            Self::Sort => {
                let mut entries = self.sortable(&value)?.clone();
                entries.sort_by(order);
                Value::Array(entries)
            }
            Self::Reverse => match value.as_ref() {
                Value::String(text) => Value::String(text.chars().rev().collect()),
                Value::Array(entries) => Value::Array(entries.iter().rev().cloned().collect()),
                other => return Err(self.wrong(other)),
            },
            Self::Length => match value.as_ref() {
                Value::String(text) => Value::from(text.chars().count()),
                Value::Array(entries) => Value::from(entries.len()),
                Value::Object(map) => Value::from(map.len()),
                other => return Err(self.wrong(other)),
            },
            Self::Keys => {
                let names = self.members(&value)?.keys();
                Value::Array(names.map(|name| Value::String(name.clone())).collect())
            }
            Self::Values => Value::Array(self.members(&value)?.values().cloned().collect()),
            Self::ToArray => match value.as_ref() {
                Value::Array(_) => return Ok(value),
                other => Value::Array(vec![other.clone()]),
            },
            Self::ToNumber => match value.as_ref() {
                Value::Number(_) => return Ok(value),
                Value::String(text) => number_in(text),
                _ => Value::Null,
            },
            Self::ToString => match value.as_ref() {
                Value::String(_) => return Ok(value),
                other => Value::String(other.to_string()),
            },
            Self::Type => Value::String(kind(&value).to_owned()),
            _ => return Err(self.wrong(&value)),
        };
        Ok(Cow::Owned(answer))
    }

    fn of_two<'a>(self, one: &Value, other: &Value, work: &Budget) -> Outcome<'a> {
        work.spend(weight(one) + weight(other))?;
        let answer = match self {
            Self::Contains => match one {
                Value::String(text) => {
                    let part = other.as_str();
                    Value::Bool(part.is_some_and(|part| text.contains(part)))
                }
                Value::Array(entries) => {
                    let mut entries = entries.iter();
                    Value::Bool(entries.any(|entry| is_same(entry, other)))
                }
                other => return Err(self.wrong(other)),
            },
            Self::StartsWith => Value::Bool(self.text(one)?.starts_with(self.text(other)?)),
            Self::EndsWith => Value::Bool(self.text(one)?.ends_with(self.text(other)?)),
            Self::Join => {
                let glue = self.text(one)?;
                let parts = self.entries(other)?.iter();
                let parts: Vec<&str> = parts
                    .map(|part| self.text(part))
                    .collect::<Result<_, _>>()?;
                work.spend((glue.len().saturating_mul(parts.len())) as u64)?;
                Value::String(parts.join(glue))
            }
            _ => return Err(self.wrong(one)),
        };
        Ok(Cow::Owned(answer))
    }

    fn merge<'a>(self, all: &'a [Node], data: &'a Value, work: &Budget) -> Outcome<'a> {
        let mut merged = Map::new();
        for node in all {
            let next = node.ask(data, work)?;
            work.spend(weight(&next))?;
            let members = self.members(&next)?.iter();
            merged.extend(members.map(|(name, value)| (name.clone(), value.clone())));
        }
        Ok(Cow::Owned(Value::Object(merged)))
    }

    /// Asks the expression of every entry, then sorts by the answers or takes the entry with the largest or smallest one.
    fn by<'a>(self, entries: &[Value], by: &Node, work: &Budget) -> Outcome<'a> {
        let mut keyed = Vec::with_capacity(entries.len());
        for entry in entries {
            keyed.push((work.own(by.ask(entry, work)?)?, entry));
        }
        self.all_alike(keyed.iter().map(|(key, _)| key))?;
        if self == Self::SortBy {
            keyed.sort_by(|(one, _), (other, _)| order(one, other));
            let sorted = keyed.into_iter();
            let sorted = sorted.map(|(_, entry)| work.own(Cow::Borrowed(entry)));
            return Ok(list(sorted.collect::<Result<_, _>>()?));
        }
        let wanted = match self {
            Self::MaxBy => Ordering::Greater,
            _ => Ordering::Less,
        };
        let best = keyed.into_iter().reduce(|best, next| {
            let is_better = order(&next.0, &best.0) == wanted;
            if is_better { next } else { best }
        });
        match best {
            Some((_, entry)) => Ok(Cow::Owned(work.own(Cow::Borrowed(entry))?)),
            None => Ok(null()),
        }
    }

    fn extreme(self, value: &Value, wanted: Ordering) -> Result<Value, ExpressionError> {
        let best = self.sortable(value)?.iter().reduce(|best, next| {
            let is_better = order(next, best) == wanted;
            if is_better { next } else { best }
        });
        Ok(best.cloned().unwrap_or(Value::Null))
    }

    /// The entries of a list that holds numbers only, or texts only.
    fn sortable(self, value: &Value) -> Result<&Vec<Value>, ExpressionError> {
        let entries = self.entries(value)?;
        self.all_alike(entries.iter())?;
        Ok(entries)
    }

    fn all_alike<'v>(self, values: impl Iterator<Item = &'v Value>) -> Result<(), ExpressionError> {
        let mut wanted = None;
        for value in values {
            let found = kind(value);
            let is_sortable = matches!(found, "number" | "string");
            if !is_sortable || *wanted.get_or_insert(found) != found {
                return Err(self.wrong(value));
            }
        }
        Ok(())
    }

    fn numbers(self, value: &Value) -> Result<Vec<&Number>, ExpressionError> {
        let entries = self.entries(value)?.iter();
        let numbers = entries.map(|one| match one {
            Value::Number(number) => Ok(number),
            other => Err(self.wrong(other)),
        });
        numbers.collect()
    }

    fn rounded(
        self,
        value: &Value,
        of_fraction: fn(f64) -> f64,
        of_whole: fn(i64) -> Option<i64>,
    ) -> Result<Value, ExpressionError> {
        let Value::Number(number) = value else {
            return Err(self.wrong(value));
        };
        if let Some(whole) = number.as_i64().and_then(of_whole) {
            return Ok(Value::from(whole));
        }
        Ok(tidy(of_fraction(number.as_f64().unwrap_or_default())))
    }

    fn entries(self, value: &Value) -> Result<&Vec<Value>, ExpressionError> {
        value.as_array().ok_or_else(|| self.wrong(value))
    }

    fn members(self, value: &Value) -> Result<&Map<String, Value>, ExpressionError> {
        value.as_object().ok_or_else(|| self.wrong(value))
    }

    fn text(self, value: &Value) -> Result<&str, ExpressionError> {
        value.as_str().ok_or_else(|| self.wrong(value))
    }

    fn wrong(self, value: &Value) -> ExpressionError {
        ExpressionError::WrongType {
            function: self.name(),
            given: kind(value),
        }
    }
}

fn not_null<'a>(all: &'a [Node], data: &'a Value, work: &Budget) -> Outcome<'a> {
    for node in all {
        let found = node.ask(data, work)?;
        if !found.is_null() {
            return Ok(found);
        }
    }
    Ok(borrowed_or_null(None))
}

const fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// The order of two numbers, or of two texts.
fn order(one: &Value, other: &Value) -> Ordering {
    if let (Value::String(one), Value::String(other)) = (one, other) {
        return one.cmp(other);
    }
    let order = one.as_f64().partial_cmp(&other.as_f64());
    order.unwrap_or(Ordering::Equal)
}

fn sum(numbers: &[&Number]) -> Value {
    let mut whole = numbers.iter().map(|one| one.as_i64());
    let whole = whole.try_fold(0_i64, |sum, one| sum.checked_add(one?));
    whole.map_or_else(|| tidy(total(numbers)), Value::from)
}

fn total(numbers: &[&Number]) -> f64 {
    numbers.iter().filter_map(|one| one.as_f64()).sum()
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a list never holds so many entries"
)]
fn average(numbers: &[&Number]) -> Value {
    if numbers.is_empty() {
        return Value::Null;
    }
    tidy(total(numbers) / numbers.len() as f64)
}

fn number_in(text: &str) -> Value {
    let read: Result<Number, _> = serde_json::from_str(text.trim());
    read.map_or(Value::Null, Value::Number)
}

/// A number as JSON: a whole one without a fraction, as the other readers of these files write it.
pub(crate) fn tidy(number: f64) -> Value {
    const LARGEST_WHOLE: f64 = 9_007_199_254_740_992.0;
    if number.fract() == 0.0 && number.abs() <= LARGEST_WHOLE {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "it is whole and within the limit"
        )]
        return Value::from(number as i64);
    }
    Number::from_f64(number).map_or(Value::Null, Value::Number)
}
