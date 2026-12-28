// SPDX-License-Identifier: Apache-2.0
//! What a tool or a job takes and gives: JSON Schema, cut down to what a form can show.

use ever_pinler_core::problem::FieldProblem;
use regex::RegexBuilder;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use time::format_description::well_known::Rfc3339;
use url::Url;

use crate::{Day, Named};

/// A pattern may not become larger than this in memory, whoever wrote it.
const LARGEST_PATTERN: usize = 1 << 20;

/// Names with what belongs under them. A name that is not described is refused.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Fields {
    /// Always an object.
    #[serde(rename = "type")]
    pub kind: FieldKind,
    /// What can be given.
    #[serde(default)]
    pub properties: Named<Field>,
    /// What has to be given.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required: Vec<String>,
    /// One of these has to be given as a whole.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub any_of: Vec<Choice>,
}

/// Names that belong together, for example a first and a last name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Choice {
    /// The names.
    pub required: Vec<String>,
}

/// One value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Field {
    /// The kind of value.
    #[serde(rename = "type")]
    pub kind: FieldKind,
    /// What a form calls it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What it means.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// What an object holds.
    #[serde(default, skip_serializing_if = "Named::is_empty")]
    pub properties: Named<Self>,
    /// What an object has to hold.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required: Vec<String>,
    /// What a list holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Box<Self>>,
    /// The only values it can have.
    #[serde(rename = "enum", default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<Value>,
    /// What it is when nobody gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    /// Values that show what is meant.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub examples: Vec<Value>,
    /// The smallest number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimum: Option<f64>,
    /// The largest number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maximum: Option<f64>,
    /// The fewest characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_length: Option<usize>,
    /// The most characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<usize>,
    /// The fewest entries of a list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_items: Option<usize>,
    /// The most entries of a list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_items: Option<usize>,
    /// What a text looks like.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// What a text stands for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<TextFormat>,
}

/// A kind of value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum FieldKind {
    /// Names with values.
    Object,
    /// A list.
    Array,
    /// A text.
    String,
    /// A number.
    Number,
    /// A whole number.
    Integer,
    /// Yes or no.
    Boolean,
}

/// What a text stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TextFormat {
    /// A mail address.
    Email,
    /// A web address.
    Uri,
    /// A day.
    Date,
    /// A moment.
    DateTime,
    /// The name of a host.
    Hostname,
}

impl Fields {
    /// Nothing to give.
    #[must_use]
    pub fn none() -> Self {
        Self::of(Named::default())
    }

    /// These, and none has to be given.
    #[must_use]
    pub const fn of(properties: Named<Field>) -> Self {
        Self {
            kind: FieldKind::Object,
            properties,
            required: Vec::new(),
            any_of: Vec::new(),
        }
    }

    /// What is wrong with these values, or nothing.
    #[must_use]
    pub fn problems(&self, values: &Map<String, Value>) -> Vec<FieldProblem> {
        let mut problems = Vec::new();
        check_members(&self.properties, &self.required, values, "", &mut problems);
        let has = |choice: &Choice| {
            choice
                .required
                .iter()
                .all(|name| is_given(values.get(name)))
        };
        if !self.any_of.is_empty() && !self.any_of.iter().any(has) {
            let choices = self
                .any_of
                .iter()
                .map(|choice| choice.required.join(" and "));
            let choices: Vec<String> = choices.collect();
            let message = format!("needs one of these: {}", choices.join(", or "));
            problems.push(problem("", message));
        }
        problems
    }

    /// These values with what the fields say about the ones nobody gave. An empty text counts as not given.
    #[must_use]
    pub fn with_defaults(&self, mut values: Map<String, Value>) -> Map<String, Value> {
        for (name, field) in self.properties.iter() {
            let Some(default) = &field.default else {
                continue;
            };
            if !is_given(values.get(name)) {
                values.insert(name.to_owned(), default.clone());
            }
        }
        values
    }

    /// Those of these values that the fields describe.
    #[must_use]
    pub fn only_known(&self, values: &Map<String, Value>) -> Map<String, Value> {
        let known = values
            .iter()
            .filter(|(name, _)| self.properties.contains(name));
        known
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect()
    }
}

/// Whether there is a value. Null and an empty text are none.
fn is_given(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::String(text)) => !text.is_empty(),
        Some(_) => true,
    }
}

fn problem(path: &str, message: impl Into<String>) -> FieldProblem {
    FieldProblem {
        path: path.to_owned(),
        message: message.into(),
    }
}

fn below(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_owned()
    } else {
        format!("{path}.{name}")
    }
}

fn check_members(
    properties: &Named<Field>,
    required: &[String],
    values: &Map<String, Value>,
    path: &str,
    problems: &mut Vec<FieldProblem>,
) {
    let missing = required.iter().filter(|name| !values.contains_key(*name));
    problems.extend(missing.map(|name| problem(&below(path, name), "is missing")));
    for (name, value) in values {
        let path = below(path, name);
        match properties.get(name) {
            Some(field) => field.check(value, &path, problems),
            None => problems.push(problem(&path, "is not known here")),
        }
    }
}

impl Field {
    /// A value of this kind with the name a form gives it, and no limit yet.
    #[must_use]
    pub fn new(kind: FieldKind, title: &str) -> Self {
        Self {
            kind,
            title: Some(title.to_owned()),
            description: None,
            properties: Named::default(),
            required: Vec::new(),
            items: None,
            choices: Vec::new(),
            default: None,
            examples: Vec::new(),
            minimum: None,
            maximum: None,
            min_length: None,
            max_length: None,
            min_items: None,
            max_items: None,
            pattern: None,
            format: None,
        }
    }

    fn check(&self, value: &Value, path: &str, problems: &mut Vec<FieldProblem>) {
        if !self.kind.holds(value) {
            problems.push(problem(path, format!("must be {}", self.kind.words())));
            return;
        }
        if !self.choices.is_empty() && !self.choices.contains(value) {
            let choices: Vec<String> = self.choices.iter().map(plain).collect();
            let message = format!("must be one of: {}", choices.join(", "));
            problems.push(problem(path, message));
            return;
        }
        match value {
            Value::Object(values) if !self.properties.is_empty() => {
                check_members(&self.properties, &self.required, values, path, problems);
            }
            Value::Array(entries) => self.check_list(entries, path, problems),
            Value::String(text) => {
                let found = self.text_problem(text);
                problems.extend(found.map(|message| problem(path, message)));
            }
            Value::Number(number) => {
                let found = self.number_problem(number.as_f64().unwrap_or_default());
                problems.extend(found.map(|message| problem(path, message)));
            }
            _ => {}
        }
    }

    fn check_list(&self, entries: &[Value], path: &str, problems: &mut Vec<FieldProblem>) {
        if let Some(least) = self.min_items.filter(|least| entries.len() < *least) {
            problems.push(problem(path, format!("must have at least {least}")));
        }
        if let Some(most) = self.max_items.filter(|most| entries.len() > *most) {
            problems.push(problem(path, format!("must have at most {most}")));
        }
        let Some(item) = &self.items else {
            return;
        };
        for (place, entry) in entries.iter().enumerate() {
            item.check(entry, &below(path, &place.to_string()), problems);
        }
    }

    fn number_problem(&self, number: f64) -> Option<String> {
        if let Some(least) = self.minimum.filter(|least| number < *least) {
            return Some(format!("must be at least {least}"));
        }
        let most = self.maximum.filter(|most| number > *most)?;
        Some(format!("must be at most {most}"))
    }

    fn text_problem(&self, text: &str) -> Option<String> {
        let length = text.chars().count();
        if let Some(least) = self.min_length.filter(|least| length < *least) {
            return Some(format!("must have at least {least} characters"));
        }
        if let Some(most) = self.max_length.filter(|most| length > *most) {
            return Some(format!("must have at most {most} characters"));
        }
        if let Some(pattern) = &self.pattern
            && !matches(pattern, text)
        {
            return Some(format!("must look like {pattern}"));
        }
        let format = self.format.filter(|format| !format.holds(text))?;
        Some(format!("must be {}", format.words()))
    }
}

/// Whether a text fits a pattern. A pattern that cannot be read fits nothing; the checks of a file refuse it before.
pub(crate) fn matches(pattern: &str, text: &str) -> bool {
    read_pattern(pattern).is_ok_and(|pattern| pattern.is_match(text))
}

pub(crate) fn read_pattern(pattern: &str) -> Result<regex::Regex, regex::Error> {
    RegexBuilder::new(pattern)
        .size_limit(LARGEST_PATTERN)
        .build()
}

fn plain(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

impl FieldKind {
    /// Whether this value is of the kind.
    #[must_use]
    pub fn holds(self, value: &Value) -> bool {
        match self {
            Self::Object => value.is_object(),
            Self::Array => value.is_array(),
            Self::String => value.is_string(),
            Self::Number => value.is_number(),
            Self::Integer => value.as_f64().is_some_and(|number| number.fract() == 0.0),
            Self::Boolean => value.is_boolean(),
        }
    }

    const fn words(self) -> &'static str {
        match self {
            Self::Object => "an object",
            Self::Array => "a list",
            Self::String => "a text",
            Self::Number => "a number",
            Self::Integer => "a whole number",
            Self::Boolean => "true or false",
        }
    }
}

impl TextFormat {
    fn holds(self, text: &str) -> bool {
        match self {
            Self::Email => is_email(text),
            Self::Uri => Url::parse(text).is_ok(),
            Self::Date => Day::try_from(text.to_owned()).is_ok(),
            Self::DateTime => time::OffsetDateTime::parse(text, &Rfc3339).is_ok(),
            Self::Hostname => is_host_name(text),
        }
    }

    const fn words(self) -> &'static str {
        match self {
            Self::Email => "a mail address",
            Self::Uri => "a web address",
            Self::Date => "a day, such as 2026-12-20",
            Self::DateTime => "a moment, such as 2026-12-20T09:00:00Z",
            Self::Hostname => "a host name, such as example.com",
        }
    }
}

fn is_email(text: &str) -> bool {
    let Some((name, host)) = text.rsplit_once('@') else {
        return false;
    };
    let is_plain = |one: char| !one.is_whitespace() && !one.is_control();
    !name.is_empty() && name.chars().all(is_plain) && is_host_name(host)
}

fn is_host_name(text: &str) -> bool {
    let is_label = |label: &str| {
        let is_fitting = |one: char| one.is_alphanumeric() || one == '-';
        let is_framed = label.starts_with('-') || label.ends_with('-');
        (1..=63).contains(&label.len()) && label.chars().all(is_fitting) && !is_framed
    };
    text.len() <= 253 && text.split('.').all(is_label)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_form_is_written_in_code_as_in_a_file() {
        let mut properties = Named::default();
        properties.put("name", Field::new(FieldKind::Integer, "Name"));
        properties.put("count", Field::new(FieldKind::Integer, "How many"));
        properties.put("name", Field::new(FieldKind::String, "Name"));
        let written = r#"{
            "type": "object",
            "properties": {
                "name": { "type": "string", "title": "Name" },
                "count": { "type": "integer", "title": "How many" }
            }
        }"#;
        let read: Fields = serde_json::from_str(written).expect("a form");
        assert_eq!(Fields::of(properties), read);
        assert_eq!(read.properties.names().next(), Some("name"));
        assert_eq!(Fields::none().problems(&Map::new()), []);
        let more = Map::from_iter([("more".to_owned(), json!(1))]);
        assert_eq!(Fields::none().problems(&more).len(), 1);
    }
}
