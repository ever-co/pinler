// SPDX-License-Identifier: Apache-2.0
//! Values that depend on something: texts, `$from` with an expression, and lists and objects of them.

use serde_json::{Map, Value};

use crate::ExpressionError;
use crate::expression::{Budget, Expression, tidy, weight};
use crate::moment::{moment_in, seconds_in};
use crate::template::{Template, TemplateError};
use crate::value::{has_value, number_of, text_of};

/// How deep a value of a file may go.
const DEEPEST: usize = 32;

/// What happens when an expression meets a kind of value it cannot work with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnWrongType {
    /// It is an error. This is how a file is checked.
    Refuse,
    /// There is no value. This is how a tool runs: a service that leaves something out does not stop the rest.
    Skip,
}

/// A value of a file that is ready to be made.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// Always the same.
    Fixed(Value),
    /// A text to fill in.
    Text(Template),
    /// The answer of an expression.
    Ask(Expression),
    /// The answer of an expression that is changed afterwards.
    Computed(Box<Computed>),
    /// A list.
    List(Vec<Self>),
    /// An object.
    Map(Vec<(String, Self)>),
}

/// The answer of an expression that is changed afterwards.
#[derive(Debug, Clone, PartialEq)]
pub struct Computed {
    from: Expression,
    words: Option<Map<String, Value>>,
    times: Option<f64>,
    kind: Option<Kind>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Number,
    Integer,
    Boolean,
    Date,
    Day,
    Seconds,
    Domain,
    Lower,
    Upper,
}

/// What a plain text of a file means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Texts {
    AreTemplates,
    AreExpressions,
}

impl Shape {
    /// Reads a value of a request, where a text is filled in.
    pub fn of_request(value: &Value) -> Result<Self, TemplateError> {
        Self::read(value, Texts::AreTemplates, 0)
    }

    /// Reads a value of an answer, where a text is an expression.
    pub fn of_answer(value: &Value) -> Result<Self, TemplateError> {
        Self::read(value, Texts::AreExpressions, 0)
    }

    fn read(value: &Value, texts: Texts, depth: usize) -> Result<Self, TemplateError> {
        if depth > DEEPEST {
            return Err(TemplateError::TooLarge);
        }
        match value {
            Value::String(text) if texts == Texts::AreTemplates => {
                Template::read(text).map(Self::Text)
            }
            Value::String(text) => read_expression(text).map(Self::Ask),
            Value::Array(entries) => {
                let entries = entries.iter().map(|one| Self::read(one, texts, depth + 1));
                entries.collect::<Result<_, _>>().map(Self::List)
            }
            Value::Object(members) if members.contains_key("$from") => {
                Computed::read(members).map(|one| Self::Computed(Box::new(one)))
            }
            Value::Object(members) => {
                let members = members.iter().map(|(name, value)| {
                    if name.starts_with('$') {
                        let message = format!("{name} stands only beside $from");
                        return Err(TemplateError::NotValid(message));
                    }
                    Ok((name.clone(), Self::read(value, texts, depth + 1)?))
                });
                members.collect::<Result<_, _>>().map(Self::Map)
            }
            fixed => Ok(Self::Fixed(fixed.clone())),
        }
    }

    /// Adds the names that its texts and its expressions ask for.
    pub(crate) fn add_names(&self, names: &mut Vec<String>) {
        match self {
            Self::Text(template) => names.extend(template.names().map(str::to_owned)),
            Self::Computed(computed) => {
                for group in ["input", "access"] {
                    names.extend(computed.from.members_of(group));
                }
            }
            Self::List(entries) => entries.iter().for_each(|one| one.add_names(names)),
            Self::Map(members) => members.iter().for_each(|(_, one)| one.add_names(names)),
            Self::Fixed(_) | Self::Ask(_) => {}
        }
    }

    /// The value for this scope. What has no value is left out, and so is a list or an object that lost everything.
    pub fn make(
        &self,
        scope: &Value,
        on_wrong: OnWrongType,
        budget: &Budget,
    ) -> Result<Option<Value>, TemplateError> {
        match self {
            Self::Fixed(value) => Ok(Some(value.clone()).filter(has_value)),
            Self::Text(template) => {
                let filled = template.fill(scope)?;
                let size = filled.as_ref().map_or(0, weight);
                budget.spend(size).map_err(|_| TemplateError::TooLarge)?;
                Ok(filled)
            }
            Self::Ask(expression) => ask(expression, scope, on_wrong, budget),
            Self::Computed(computed) => computed.make(scope, on_wrong, budget),
            Self::List(entries) => {
                let made = entries.iter().map(|one| one.make(scope, on_wrong, budget));
                let made: Vec<Value> = made
                    .filter_map(Result::transpose)
                    .collect::<Result<_, _>>()?;
                let has_lost_all = made.is_empty() && !entries.is_empty();
                Ok((!has_lost_all).then_some(Value::Array(made)))
            }
            Self::Map(members) => {
                let mut made = Map::new();
                for (name, member) in members {
                    if let Some(value) = member.make(scope, on_wrong, budget)? {
                        made.insert(name.clone(), value);
                    }
                }
                let has_lost_all = made.is_empty() && !members.is_empty();
                Ok((!has_lost_all).then_some(Value::Object(made)))
            }
        }
    }
}

pub(crate) fn read_expression(text: &str) -> Result<Expression, TemplateError> {
    Expression::read(text).map_err(|error| TemplateError::Expression {
        text: text.to_owned(),
        error,
    })
}

/// The answer of an expression, or nothing when it has none.
pub(crate) fn ask(
    expression: &Expression,
    data: &Value,
    on_wrong: OnWrongType,
    budget: &Budget,
) -> Result<Option<Value>, TemplateError> {
    match expression.ask(data, budget) {
        Ok(found) => Ok(Some(found).filter(has_value)),
        Err(ExpressionError::WrongType { .. }) if on_wrong == OnWrongType::Skip => Ok(None),
        Err(error) => Err(TemplateError::Expression {
            text: expression.text().to_owned(),
            error,
        }),
    }
}

impl Computed {
    fn read(members: &Map<String, Value>) -> Result<Self, TemplateError> {
        let refused = |message: String| Err(TemplateError::NotValid(message));
        let mut computed = None;
        if let Some(Value::String(text)) = members.get("$from") {
            computed = Some(Self {
                from: read_expression(text)?,
                words: None,
                times: None,
                kind: None,
            });
        }
        let Some(mut computed) = computed else {
            return refused("$from must be an expression".to_owned());
        };
        for (name, value) in members {
            match (name.as_str(), value) {
                ("$from", _) => {}
                ("$words", Value::Object(words)) => computed.words = Some(words.clone()),
                ("$times", Value::Number(factor)) => computed.times = factor.as_f64(),
                ("$as", Value::String(kind)) => computed.kind = Some(Kind::read(kind)?),
                _ => {
                    return refused(format!(
                        "{name} is not known beside $from, or has another kind of value"
                    ));
                }
            }
        }
        Ok(computed)
    }

    fn make(
        &self,
        scope: &Value,
        on_wrong: OnWrongType,
        budget: &Budget,
    ) -> Result<Option<Value>, TemplateError> {
        let mut value = ask(&self.from, scope, on_wrong, budget)?;
        if let Some(words) = &self.words {
            value = value.and_then(|found| translate(words, &found));
        }
        if let Some(factor) = self.times {
            value = value
                .and_then(|found| number_of(&found))
                .map(|found| times(found, factor));
        }
        if let Some(kind) = self.kind {
            value = value.and_then(|found| kind.convert(&found));
        }
        Ok(value.filter(has_value))
    }
}

/// The word for a value, else the one that stands for all others.
fn translate(words: &Map<String, Value>, value: &Value) -> Option<Value> {
    let word = text_of(value).and_then(|text| words.get(&text));
    word.or_else(|| words.get("*")).cloned()
}

/// Both numbers multiplied, with 12 digits, so 0.1 times 3 is 0.3.
fn times(number: f64, factor: f64) -> Value {
    let product = format!("{:.11e}", number * factor);
    product.parse().map_or(Value::Null, tidy)
}

impl Kind {
    fn read(text: &str) -> Result<Self, TemplateError> {
        Ok(match text {
            "text" => Self::Text,
            "number" => Self::Number,
            "integer" => Self::Integer,
            "boolean" => Self::Boolean,
            "date" => Self::Date,
            "day" => Self::Day,
            "seconds" => Self::Seconds,
            "domain" => Self::Domain,
            "lower" => Self::Lower,
            "upper" => Self::Upper,
            other => {
                return Err(TemplateError::NotValid(format!(
                    "$as does not know {other}"
                )));
            }
        })
    }

    fn convert(self, value: &Value) -> Option<Value> {
        match self {
            Self::Text => text_of(value).map(Value::String),
            Self::Number => match value {
                Value::Number(_) => Some(value.clone()),
                other => number_of(other).map(tidy),
            },
            Self::Integer => number_of(value).map(|number| tidy((number + 0.5).floor())),
            Self::Boolean => yes_or_no(value).map(Value::Bool),
            Self::Date => moment_in(value).map(Value::String),
            Self::Day => moment_in(value).and_then(|moment| moment.get(..10).map(Value::from)),
            Self::Seconds => seconds_in(value).map(Value::from),
            Self::Domain => text_of(value)
                .as_deref()
                .and_then(domain_of)
                .map(Value::String),
            Self::Lower => text_of(value).map(|text| Value::String(text.to_lowercase())),
            Self::Upper => text_of(value).map(|text| Value::String(text.to_uppercase())),
        }
    }
}

/// The host of an address in lower case, without `www.`: `https://www.Example.com/about` and `example.com` both give
/// `example.com`.
fn domain_of(text: &str) -> Option<String> {
    let text = text.trim().to_lowercase();
    let after_scheme = text
        .split_once("://")
        .filter(|(scheme, _)| is_scheme(scheme));
    let rest = after_scheme.map_or(text.as_str(), |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    let host = strip_port(host);
    let host = host.strip_prefix("www.").unwrap_or(host);
    let host = host.strip_suffix('.').unwrap_or(host);
    let labels: Vec<&str> = host.split('.').collect();
    let is_label = |label: &&str| !label.is_empty() && !label.contains(char::is_whitespace);
    let is_domain = labels.len() >= 2 && labels.iter().all(is_label);
    is_domain.then(|| host.to_owned())
}

fn is_scheme(text: &str) -> bool {
    let mut letters = text.chars();
    let starts_well = letters.next().is_some_and(|one| one.is_ascii_lowercase());
    let is_rest =
        |one: char| one.is_ascii_lowercase() || one.is_ascii_digit() || "+.-".contains(one);
    starts_well && letters.all(is_rest)
}

fn strip_port(host: &str) -> &str {
    match host.rsplit_once(':') {
        Some((name, port)) if !port.is_empty() && port.chars().all(|one| one.is_ascii_digit()) => {
            name
        }
        _ => host,
    }
}

fn yes_or_no(value: &Value) -> Option<bool> {
    let text = text_of(value)?.to_lowercase();
    match text.as_str() {
        "true" | "yes" | "1" => Some(true),
        "false" | "no" | "0" => Some(false),
        _ => None,
    }
}
