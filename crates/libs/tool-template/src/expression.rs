// SPDX-License-Identifier: Apache-2.0
//! Expressions over JSON, written in JMESPath. An expression comes from a file somebody else wrote, and an answer from a
//! service nobody here controls, so the work an expression may do is counted and ends at a limit.

mod function;

use std::borrow::Cow;
use std::cell::Cell;

use jmespath::ast::{Ast, Comparator};
use serde_json::{Map, Value};

use function::Function;
pub(crate) use function::tidy;

/// The longest expression.
pub(crate) const LONGEST: usize = 2_000;
/// The most signs, such as dots and brackets, in one expression. It bounds how deep an expression can go.
const MOST_SIGNS: usize = 200;
/// The work a [`Budget`] allows. Reading a member costs one, and copying a value costs one for each value in it.
const MOST_WORK: u64 = 5_000_000;
/// So many bytes of text cost as much as one value.
const TEXT_PER_WORK: usize = 64;

/// Why an expression cannot be used, or has no answer.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExpressionError {
    /// It is not written correctly.
    #[error("{0}")]
    NotValid(String),
    /// A function got a value it cannot work with.
    #[error("{function} cannot take {given}")]
    WrongType {
        /// The function.
        function: &'static str,
        /// The kind of value it got.
        given: &'static str,
    },
    /// It did more work than the budget allows.
    #[error("it takes too many steps for this answer")]
    TooMuchWork,
}

type Outcome<'a> = Result<Cow<'a, Value>, ExpressionError>;

/// An expression that is ready to be asked.
#[derive(Debug, Clone, PartialEq)]
pub struct Expression {
    text: String,
    root: Node,
}

impl Expression {
    /// Reads an expression. An unknown function and a wrong number of arguments are found here.
    pub fn read(text: &str) -> Result<Self, ExpressionError> {
        check_size(text)?;
        let ast = jmespath::parse(text).map_err(|error| {
            let first_line = error.to_string().lines().next().map(str::to_owned);
            ExpressionError::NotValid(first_line.unwrap_or_default())
        })?;
        Ok(Self {
            text: text.to_owned(),
            root: Node::of(ast)?,
        })
    }

    /// How it is written.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The members of this name that it reads, written `input.limit`.
    #[must_use]
    pub fn members_of(&self, group: &str) -> Vec<String> {
        let mut members = Vec::new();
        self.root.add_members(group, &mut members);
        members
    }

    /// Its answer for this value. What is not there is null.
    pub fn ask(&self, data: &Value, budget: &Budget) -> Result<Value, ExpressionError> {
        let found = self.root.ask(data, budget)?;
        budget.own(found)
    }
}

/// Refuses what could take the reader of expressions too deep.
fn check_size(text: &str) -> Result<(), ExpressionError> {
    if text.chars().count() > LONGEST {
        let log = format!("it is longer than {LONGEST} characters");
        return Err(ExpressionError::NotValid(log));
    }
    if signs(text) > MOST_SIGNS {
        let log = format!("it holds more than {MOST_SIGNS} signs");
        return Err(ExpressionError::NotValid(log));
    }
    Ok(())
}

/// The signs outside of quotes.
fn signs(text: &str) -> usize {
    let mut count = 0;
    let mut open: Option<char> = None;
    let mut is_escaped = false;
    for one in text.chars() {
        match open {
            Some(_) if is_escaped => is_escaped = false,
            Some(_) if one == '\\' => is_escaped = true,
            Some(quote) if one == quote => open = None,
            None if matches!(one, '\'' | '"' | '`') => open = Some(one),
            None if one.is_ascii_punctuation() && one != '_' => count += 1,
            Some(_) | None => {}
        }
    }
    count
}

/// The work that all expressions over one answer may do together.
#[derive(Debug)]
pub struct Budget(Cell<u64>);

impl Default for Budget {
    fn default() -> Self {
        Self(Cell::new(MOST_WORK))
    }
}

impl Budget {
    /// So many steps, for a smaller piece of work than one answer.
    #[must_use]
    pub const fn of(steps: u64) -> Self {
        Self(Cell::new(steps))
    }

    pub(crate) fn spend(&self, amount: u64) -> Result<(), ExpressionError> {
        let left = self.0.get().checked_sub(amount);
        self.0.set(left.ok_or(ExpressionError::TooMuchWork)?);
        Ok(())
    }

    /// The value itself. A borrowed one is copied, which costs its size.
    fn own(&self, value: Cow<'_, Value>) -> Result<Value, ExpressionError> {
        if let Cow::Borrowed(value) = value {
            self.spend(weight(value))?;
        }
        Ok(value.into_owned())
    }
}

pub(crate) fn weight(value: &Value) -> u64 {
    match value {
        Value::String(text) => 1 + (text.len() / TEXT_PER_WORK) as u64,
        Value::Array(list) => 1 + list.iter().map(weight).sum::<u64>(),
        Value::Object(map) => 1 + map.values().map(weight).sum::<u64>(),
        Value::Null | Value::Bool(_) | Value::Number(_) => 1,
    }
}

/// Null, false and what is empty do not hold. Zero does.
pub(crate) fn is_true(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(holds) => *holds,
        Value::Number(_) => true,
        Value::String(text) => !text.is_empty(),
        Value::Array(list) => !list.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

/// Whether two values are the same, with 1 and 1.0 as one number.
pub(crate) fn is_same(one: &Value, other: &Value) -> bool {
    match (one, other) {
        (Value::Number(one), Value::Number(other)) => {
            one == other || one.as_f64() == other.as_f64()
        }
        (Value::Array(one), Value::Array(other)) => {
            let mut pairs = one.iter().zip(other);
            one.len() == other.len() && pairs.all(|(one, other)| is_same(one, other))
        }
        (Value::Object(one), Value::Object(other)) => {
            let mut members = one.iter();
            let is_in_other = |(name, value): (&String, &Value)| {
                other.get(name).is_some_and(|there| is_same(value, there))
            };
            one.len() == other.len() && members.all(is_in_other)
        }
        (one, other) => one == other,
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Node {
    Itself,
    Field(String),
    Index(i64),
    Slice(Slice),
    Literal(Value),
    Compare(Comparator, Box<Node>, Box<Node>),
    OnlyIf(Box<Node>, Box<Node>),
    Flatten(Box<Node>),
    Call(Function, Vec<Node>),
    List(Vec<Node>),
    Map(Vec<(String, Node)>),
    Not(Box<Node>),
    Each(Box<Node>, Box<Node>),
    Members(Box<Node>),
    And(Box<Node>, Box<Node>),
    Or(Box<Node>, Box<Node>),
    Then(Box<Node>, Box<Node>),
    /// An expression handed to a function, which asks it itself.
    Handed(Box<Node>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Slice {
    start: Option<i64>,
    stop: Option<i64>,
    step: i64,
}

impl Node {
    fn of(ast: Ast) -> Result<Self, ExpressionError> {
        let both = |one: Box<Ast>, other: Box<Ast>| Ok((Self::boxed(one)?, Self::boxed(other)?));
        Ok(match ast {
            Ast::Identity { .. } => Self::Itself,
            Ast::Field { name, .. } => Self::Field(name),
            Ast::Index { idx, .. } => Self::Index(idx.into()),
            Ast::Literal { value, .. } => Self::Literal(literal(&value)?),
            Ast::Slice {
                start, stop, step, ..
            } => Self::slice(start, stop, step)?,
            Ast::Comparison {
                comparator,
                lhs,
                rhs,
                ..
            } => {
                let (one, other) = both(lhs, rhs)?;
                Self::Compare(comparator, one, other)
            }
            Ast::Condition {
                predicate, then, ..
            } => {
                let (predicate, then) = both(predicate, then)?;
                Self::OnlyIf(predicate, then)
            }
            Ast::Projection { lhs, rhs, .. } => {
                let (list, each) = both(lhs, rhs)?;
                Self::Each(list, each)
            }
            Ast::And { lhs, rhs, .. } => {
                let (one, other) = both(lhs, rhs)?;
                Self::And(one, other)
            }
            Ast::Or { lhs, rhs, .. } => {
                let (one, other) = both(lhs, rhs)?;
                Self::Or(one, other)
            }
            Ast::Subexpr { lhs, rhs, .. } => {
                let (first, then) = both(lhs, rhs)?;
                Self::Then(first, then)
            }
            Ast::Expref { ast, .. } => Self::Handed(Self::boxed(ast)?),
            Ast::Flatten { node, .. } => Self::Flatten(Self::boxed(node)?),
            Ast::Not { node, .. } => Self::Not(Self::boxed(node)?),
            Ast::ObjectValues { node, .. } => Self::Members(Self::boxed(node)?),
            Ast::MultiList { elements, .. } => Self::List(Self::all(elements)?),
            Ast::MultiHash { elements, .. } => {
                let pairs = elements.into_iter();
                let pairs = pairs.map(|pair| Ok((pair.key, Self::of(pair.value)?)));
                Self::Map(pairs.collect::<Result<_, _>>()?)
            }
            Ast::Function { name, args, .. } => {
                let arguments = Self::all(args)?;
                let function = Function::named(&name, &arguments)?;
                Self::Call(function, arguments)
            }
        })
    }

    #[expect(
        clippy::boxed_local,
        reason = "the reader of expressions hands out boxes"
    )]
    fn boxed(ast: Box<Ast>) -> Result<Box<Self>, ExpressionError> {
        Self::of(*ast).map(Box::new)
    }

    fn all(nodes: Vec<Ast>) -> Result<Vec<Self>, ExpressionError> {
        nodes.into_iter().map(Self::of).collect()
    }

    fn slice(start: Option<i32>, end: Option<i32>, step: i32) -> Result<Self, ExpressionError> {
        if step == 0 {
            let log = "the step of a slice is never 0".to_owned();
            return Err(ExpressionError::NotValid(log));
        }
        Ok(Self::Slice(Slice {
            start: start.map(i64::from),
            stop: end.map(i64::from),
            step: step.into(),
        }))
    }

    fn add_members(&self, group: &str, members: &mut Vec<String>) {
        if let Self::Then(first, then) = self
            && let (Self::Field(source), Self::Field(name)) = (first.as_ref(), then.as_ref())
            && source == group
        {
            members.push(format!("{group}.{name}"));
        }
        let mut look = |node: &Self| node.add_members(group, members);
        match self {
            Self::Compare(_, one, other)
            | Self::OnlyIf(one, other)
            | Self::Each(one, other)
            | Self::And(one, other)
            | Self::Or(one, other)
            | Self::Then(one, other) => {
                look(one);
                look(other);
            }
            Self::Flatten(one) | Self::Not(one) | Self::Members(one) | Self::Handed(one) => {
                look(one);
            }
            Self::Call(_, nodes) | Self::List(nodes) => nodes.iter().for_each(look),
            Self::Map(pairs) => pairs.iter().for_each(|(_, node)| look(node)),
            Self::Itself | Self::Field(_) | Self::Index(_) | Self::Slice(_) | Self::Literal(_) => {}
        }
    }

    /// Its answer for every entry of a list, without the ones that give null.
    fn ask_each(&self, entries: &Value, work: &Budget) -> Outcome<'static> {
        let Value::Array(entries) = entries else {
            return Ok(null());
        };
        let mut found = Vec::new();
        for one in entries {
            let one = self.ask(one, work)?;
            if !one.is_null() {
                found.push(work.own(one)?);
            }
        }
        Ok(list(found))
    }

    fn ask<'a>(&'a self, data: &'a Value, work: &Budget) -> Outcome<'a> {
        work.spend(1)?;
        match self {
            Self::Itself => Ok(Cow::Borrowed(data)),
            Self::Literal(value) => Ok(Cow::Borrowed(value)),
            Self::Field(name) => Ok(borrowed_or_null(data.get(name))),
            Self::Index(index) => Ok(borrowed_or_null(entry(data, *index))),
            Self::Slice(slice) => slice.ask(data, work),
            Self::Not(node) => {
                let holds = is_true(&*node.ask(data, work)?);
                Ok(Cow::Owned(Value::Bool(!holds)))
            }
            Self::And(one, other) => {
                let first = one.ask(data, work)?;
                if is_true(&first) {
                    return other.ask(data, work);
                }
                Ok(first)
            }
            Self::Or(one, other) => {
                let first = one.ask(data, work)?;
                if is_true(&first) {
                    return Ok(first);
                }
                other.ask(data, work)
            }
            Self::OnlyIf(predicate, then) => {
                if is_true(&*predicate.ask(data, work)?) {
                    return then.ask(data, work);
                }
                Ok(null())
            }
            Self::Compare(comparator, one, other) => {
                let one = one.ask(data, work)?;
                let other = other.ask(data, work)?;
                work.spend(weight(&one).min(weight(&other)))?;
                Ok(Cow::Owned(compared(comparator, &one, &other)))
            }
            Self::Then(first, then) => match first.ask(data, work)? {
                Cow::Borrowed(found) => then.ask(found, work),
                Cow::Owned(found) => {
                    let answer = then.ask(&found, work)?;
                    Ok(Cow::Owned(work.own(answer)?))
                }
            },
            Self::Members(node) => match node.ask(data, work)? {
                Cow::Borrowed(Value::Object(map)) => {
                    work.spend(map.values().map(weight).sum())?;
                    Ok(list(map.values().cloned().collect()))
                }
                Cow::Owned(Value::Object(map)) => {
                    Ok(list(map.into_iter().map(|(_, one)| one).collect()))
                }
                _ => Ok(null()),
            },
            Self::Flatten(node) => {
                let found = node.ask(data, work)?;
                let Value::Array(entries) = work.own(found)? else {
                    return Ok(null());
                };
                let entries = entries.into_iter().flat_map(|one| match one {
                    Value::Array(inner) => inner,
                    other => vec![other],
                });
                Ok(list(entries.collect()))
            }
            Self::Each(entries, each) => each.ask_each(&*entries.ask(data, work)?, work),
            Self::List(nodes) => {
                if data.is_null() {
                    return Ok(null());
                }
                let entries = nodes.iter().map(|node| work.own(node.ask(data, work)?));
                Ok(list(entries.collect::<Result<_, _>>()?))
            }
            Self::Map(pairs) => {
                if data.is_null() {
                    return Ok(null());
                }
                let members = pairs
                    .iter()
                    .map(|(name, node)| Ok((name.clone(), work.own(node.ask(data, work)?)?)));
                let members: Map<String, Value> =
                    members.collect::<Result<_, ExpressionError>>()?;
                Ok(Cow::Owned(Value::Object(members)))
            }
            Self::Call(function, arguments) => function.ask(arguments, data, work),
            Self::Handed(_) => Err(ExpressionError::NotValid(
                "an expression after & stands only where a function takes one".to_owned(),
            )),
        }
    }
}

impl Slice {
    fn ask<'a>(self, data: &Value, work: &Budget) -> Outcome<'a> {
        let Value::Array(entries) = data else {
            return Ok(null());
        };
        let length = i64::try_from(entries.len()).unwrap_or(i64::MAX);
        let is_forward = self.step > 0;
        let (low, high) = if is_forward {
            (0, length)
        } else {
            (-1, length - 1)
        };
        let place = |asked: Option<i64>, instead: i64| {
            let Some(asked) = asked else {
                return instead;
            };
            let counted = if asked < 0 { asked + length } else { asked };
            counted.clamp(low, high)
        };
        let (first, last) = if is_forward { (low, high) } else { (high, low) };
        let stop = place(self.stop, last);
        let mut at = place(self.start, first);
        let mut found = Vec::new();
        while (is_forward && at < stop) || (!is_forward && at > stop) {
            if let Some(one) = entry(data, at) {
                found.push(work.own(Cow::Borrowed(one))?);
            }
            at += self.step;
        }
        Ok(list(found))
    }
}

/// The value a literal stands for.
fn literal(value: &jmespath::Variable) -> Result<Value, ExpressionError> {
    serde_json::to_value(value).map_err(|error| ExpressionError::NotValid(error.to_string()))
}

const fn null<'a>() -> Cow<'a, Value> {
    Cow::Owned(Value::Null)
}

const fn list<'a>(entries: Vec<Value>) -> Cow<'a, Value> {
    Cow::Owned(Value::Array(entries))
}

fn borrowed_or_null(value: Option<&Value>) -> Cow<'_, Value> {
    value.map_or_else(null, Cow::Borrowed)
}

/// The entry of a list, counted from its end when the place is negative.
fn entry(data: &Value, index: i64) -> Option<&Value> {
    let entries = data.as_array()?;
    let place = if index < 0 {
        index + i64::try_from(entries.len()).ok()?
    } else {
        index
    };
    entries.get(usize::try_from(place).ok()?)
}

/// Sizes are compared between numbers only; between other values the answer is null.
fn compared(comparator: &Comparator, one: &Value, other: &Value) -> Value {
    let is_equal = || is_same(one, other);
    let order = || one.as_f64()?.partial_cmp(&other.as_f64()?);
    let sized = |fits: fn(std::cmp::Ordering) -> bool| {
        order().map_or(Value::Null, |found| Value::Bool(fits(found)))
    };
    match comparator {
        Comparator::Equal => Value::Bool(is_equal()),
        Comparator::NotEqual => Value::Bool(!is_equal()),
        Comparator::LessThan => sized(std::cmp::Ordering::is_lt),
        Comparator::LessThanEqual => sized(std::cmp::Ordering::is_le),
        Comparator::GreaterThan => sized(std::cmp::Ordering::is_gt),
        Comparator::GreaterThanEqual => sized(std::cmp::Ordering::is_ge),
    }
}
