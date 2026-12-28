// SPDX-License-Identifier: Apache-2.0
//! The fields a person fills in: settings, the inputs of an offer, the credentials of an account. The web app draws
//! every form from these, so no plugin needs a page of its own.

use std::collections::BTreeSet;

use ever_pinler_core::problem::FieldProblem;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// One choice of a select.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Choice {
    /// What is stored.
    pub value: String,
    /// What a person reads.
    pub label: String,
}

/// Where the choices of a select come from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Choices {
    /// These.
    Fixed(Vec<Choice>),
    /// A list the host keeps under this name, for example the page rules that run only when chosen.
    FromHost(String),
}

impl Choices {
    /// These values, each shown as it is stored.
    #[must_use]
    pub fn plain(values: &[&str]) -> Self {
        let choice = |value: &&str| Choice {
            value: (*value).to_owned(),
            label: (*value).to_owned(),
        };
        Self::Fixed(values.iter().map(choice).collect())
    }
}

/// What a field takes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FieldKind {
    /// One line of text.
    Text {
        /// The longest text, counted the way a browser counts.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_length: Option<usize>,
    },
    /// Several lines of text.
    Textarea {
        /// The longest text, counted the way a browser counts.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_length: Option<usize>,
    },
    /// A number.
    Number {
        /// The smallest value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        minimum: Option<f64>,
        /// The largest value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        maximum: Option<f64>,
        /// Whether it must be a whole number.
        #[serde(default)]
        whole: bool,
    },
    /// On or off.
    Switch,
    /// One of several choices.
    Select {
        /// The choices.
        choices: Choices,
    },
}

/// One field of a form.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Field {
    /// The name of the value.
    pub name: String,
    /// What a person reads above it.
    pub label: String,
    /// What it takes.
    #[serde(flatten)]
    pub kind: FieldKind,
    /// Whether it must be filled in.
    #[serde(default)]
    pub required: bool,
    /// An example shown while it is empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// A sentence of help below it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    /// The value when nothing was chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    /// Whether the older description of this form says outright that the field may stay empty. It changes nothing a
    /// person sees; the lists the older version wrote keep `required: false` here and nothing on the other fields.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub says_optional: bool,
}

impl Field {
    fn new(name: impl Into<String>, label: impl Into<String>, kind: FieldKind) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            kind,
            required: false,
            placeholder: None,
            help: None,
            default: None,
            says_optional: false,
        }
    }

    /// The older description says outright that it may stay empty.
    #[must_use]
    pub const fn says_optional(mut self) -> Self {
        self.says_optional = true;
        self
    }

    /// One line of text.
    #[must_use]
    pub fn text(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(name, label, FieldKind::Text { max_length: None })
    }

    /// Several lines of text.
    #[must_use]
    pub fn textarea(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(name, label, FieldKind::Textarea { max_length: None })
    }

    /// Any number.
    #[must_use]
    pub fn number(name: impl Into<String>, label: impl Into<String>) -> Self {
        let kind = FieldKind::Number {
            minimum: None,
            maximum: None,
            whole: false,
        };
        Self::new(name, label, kind)
    }

    /// A whole number between two limits, both included.
    #[must_use]
    pub fn whole_number(
        name: impl Into<String>,
        label: impl Into<String>,
        minimum: i32,
        maximum: i32,
    ) -> Self {
        let kind = FieldKind::Number {
            minimum: Some(f64::from(minimum)),
            maximum: Some(f64::from(maximum)),
            whole: true,
        };
        Self::new(name, label, kind)
    }

    /// A number without a fraction. Without limits of its own unless they are added.
    #[must_use]
    pub fn whole(name: impl Into<String>, label: impl Into<String>) -> Self {
        let kind = FieldKind::Number {
            minimum: None,
            maximum: None,
            whole: true,
        };
        Self::new(name, label, kind)
    }

    /// The smallest value of a number. It does nothing for a field of another kind.
    #[must_use]
    pub const fn at_least(mut self, limit: f64) -> Self {
        if let FieldKind::Number { minimum, .. } = &mut self.kind {
            *minimum = Some(limit);
        }
        self
    }

    /// The largest value of a number. It does nothing for a field of another kind.
    #[must_use]
    pub const fn at_most(mut self, limit: f64) -> Self {
        if let FieldKind::Number { maximum, .. } = &mut self.kind {
            *maximum = Some(limit);
        }
        self
    }

    /// On or off.
    #[must_use]
    pub fn switch(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(name, label, FieldKind::Switch)
    }

    /// One of these choices.
    #[must_use]
    pub fn select(name: impl Into<String>, label: impl Into<String>, choices: Choices) -> Self {
        Self::new(name, label, FieldKind::Select { choices })
    }

    /// It must be filled in.
    #[must_use]
    pub const fn required(mut self) -> Self {
        self.required = true;
        self
    }

    /// An example shown while it is empty.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = Some(text.into());
        self
    }

    /// A sentence of help.
    #[must_use]
    pub fn help(mut self, text: impl Into<String>) -> Self {
        self.help = Some(text.into());
        self
    }

    /// The value when nothing was chosen.
    #[must_use]
    pub fn default(mut self, value: impl Into<Value>) -> Self {
        self.default = Some(value.into());
        self
    }

    fn problem_with(&self, value: &Value) -> Option<String> {
        match &self.kind {
            FieldKind::Text { max_length } | FieldKind::Textarea { max_length } => {
                text_problem(value, *max_length)
            }
            FieldKind::Number {
                minimum,
                maximum,
                whole,
            } => number_problem(value, *minimum, *maximum, *whole),
            FieldKind::Switch => (!value.is_boolean()).then(|| "It must be on or off.".to_owned()),
            FieldKind::Select { choices } => choice_problem(value, choices),
        }
    }

    fn json_schema(&self) -> Value {
        let mut schema = match &self.kind {
            FieldKind::Text { max_length } | FieldKind::Textarea { max_length } => with_limits(
                json!({ "type": "string" }),
                &[("maxLength", max_length.map(Value::from))],
            ),
            FieldKind::Number {
                minimum,
                maximum,
                whole,
            } => {
                let kind = if *whole { "integer" } else { "number" };
                let limits = [
                    ("minimum", minimum.map(Value::from)),
                    ("maximum", maximum.map(Value::from)),
                ];
                with_limits(json!({ "type": kind }), &limits)
            }
            FieldKind::Switch => json!({ "type": "boolean" }),
            FieldKind::Select { choices } => match choices {
                Choices::Fixed(fixed) => {
                    let values: Vec<&str> = fixed.iter().map(|one| one.value.as_str()).collect();
                    json!({ "type": "string", "enum": values })
                }
                Choices::FromHost(list) => json!({ "type": "string", "x-pinler-choices": list }),
            },
        };
        schema["title"] = Value::from(self.label.clone());
        if let Some(help) = &self.help {
            schema["description"] = Value::from(help.clone());
        }
        if let Some(default) = &self.default {
            schema["default"] = default.clone();
        }
        schema
    }
}

fn with_limits(mut schema: Value, limits: &[(&str, Option<Value>)]) -> Value {
    for (name, limit) in limits {
        if let Some(limit) = limit {
            schema[*name] = limit.clone();
        }
    }
    schema
}

fn text_problem(value: &Value, max_length: Option<usize>) -> Option<String> {
    let Some(text) = value.as_str() else {
        return Some("It must be a text.".to_owned());
    };
    let limit = max_length?;
    let length = text.encode_utf16().count();
    (length > limit).then(|| format!("It must be {limit} characters or fewer."))
}

fn number_problem(
    value: &Value,
    minimum: Option<f64>,
    maximum: Option<f64>,
    whole: bool,
) -> Option<String> {
    let Some(number) = value.as_f64() else {
        return Some("It must be a number.".to_owned());
    };
    if whole && number.fract() != 0.0 {
        return Some("It must be a whole number.".to_owned());
    }
    if let Some(minimum) = minimum.filter(|minimum| number < *minimum) {
        return Some(format!("It must be {minimum} or more."));
    }
    if let Some(maximum) = maximum.filter(|maximum| number > *maximum) {
        return Some(format!("It must be {maximum} or less."));
    }
    None
}

fn choice_problem(value: &Value, choices: &Choices) -> Option<String> {
    let Some(text) = value.as_str() else {
        return Some("It must be one of the choices.".to_owned());
    };
    let Choices::Fixed(fixed) = choices else {
        return None;
    };
    let known = fixed.iter().any(|choice| choice.value == text);
    (!known).then(|| "It must be one of the choices.".to_owned())
}

/// The fields of a form, in the order a person sees them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct SettingsSchema {
    /// The fields.
    pub fields: Vec<Field>,
}

impl SettingsSchema {
    /// A form with these fields.
    #[must_use]
    pub const fn new(fields: Vec<Field>) -> Self {
        Self { fields }
    }

    /// Whether there is nothing to fill in.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    /// The same rules as a JSON schema, for agents and for other programs.
    #[must_use]
    pub fn json_schema(&self) -> Value {
        let mut properties = Map::new();
        for field in &self.fields {
            properties.insert(field.name.clone(), field.json_schema());
        }
        let required: Vec<&str> = self
            .fields
            .iter()
            .filter(|field| field.required)
            .map(|field| field.name.as_str())
            .collect();
        json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        })
    }

    /// What is wrong with these values. Choices that come from the host are checked by the host.
    #[must_use]
    pub fn problems(&self, values: &Map<String, Value>) -> Vec<FieldProblem> {
        let mut problems = Vec::new();
        for field in &self.fields {
            let found = match values.get(&field.name) {
                None | Some(Value::Null) => {
                    field.required.then(|| "It must be filled in.".to_owned())
                }
                Some(value) => field.problem_with(value),
            };
            if let Some(message) = found {
                problems.push(FieldProblem {
                    path: field.name.clone(),
                    message,
                });
            }
        }
        let known: BTreeSet<&str> = self
            .fields
            .iter()
            .map(|field| field.name.as_str())
            .collect();
        for name in values.keys().filter(|name| !known.contains(name.as_str())) {
            problems.push(FieldProblem {
                path: name.clone(),
                message: "There is no such setting.".to_owned(),
            });
        }
        problems
    }

    /// The values with every default filled in where nothing was chosen.
    #[must_use]
    pub fn with_defaults(&self, mut values: Map<String, Value>) -> Map<String, Value> {
        for field in &self.fields {
            let missing = values.get(&field.name).is_none_or(Value::is_null);
            if let Some(default) = field.default.as_ref().filter(|_| missing) {
                values.insert(field.name.clone(), default.clone());
            }
        }
        values
    }
}

/// One credential of an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CredentialField {
    /// The name of the value.
    pub name: String,
    /// What a person reads above it.
    pub label: String,
    /// Whether it is a secret: sealed, never shown again, and never taken from an agent.
    pub secret: bool,
    /// Whether an account is incomplete without it.
    #[serde(default)]
    pub required: bool,
    /// The variable an operator sets to give the whole installation this value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variable: Option<String>,
}

impl CredentialField {
    /// A secret that must be there.
    #[must_use]
    pub fn secret(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            label: label.into(),
            secret: true,
            required: true,
            variable: None,
        }
    }

    /// A value that is shown, such as the address of a site.
    #[must_use]
    pub fn plain(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            secret: false,
            ..Self::secret(name, label)
        }
    }

    /// An account is complete without it.
    #[must_use]
    pub const fn optional(mut self) -> Self {
        self.required = false;
        self
    }

    /// The variable that stands in for it.
    #[must_use]
    pub fn or_variable(mut self, name: impl Into<String>) -> Self {
        self.variable = Some(name.into());
        self
    }
}

/// The credentials of an account, and which of them are enough.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct CredentialsSchema {
    /// The fields, in the order a person sees them.
    pub fields: Vec<CredentialField>,
    /// Sets of fields that are each enough beside the required ones, for example an access token, or a refresh token
    /// with the id and the secret of a client. Empty: the required fields are enough.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub any_of: Vec<Vec<String>>,
}

impl CredentialsSchema {
    /// Credentials with these fields.
    #[must_use]
    pub const fn new(fields: Vec<CredentialField>) -> Self {
        Self {
            fields,
            any_of: Vec::new(),
        }
    }

    /// One more set of fields that is enough.
    #[must_use]
    pub fn or_enough(mut self, names: &[&str]) -> Self {
        let set = names.iter().map(|name| (*name).to_owned()).collect();
        self.any_of.push(set);
        self
    }

    /// Whether an account that has these fields filled in can be used.
    #[must_use]
    pub fn is_complete(&self, filled: &BTreeSet<&str>) -> bool {
        let required = self.fields.iter().filter(|field| field.required);
        let has_required = required
            .into_iter()
            .all(|field| filled.contains(field.name.as_str()));
        let has_a_set = self.any_of.is_empty()
            || self
                .any_of
                .iter()
                .any(|set| set.iter().all(|name| filled.contains(name.as_str())));
        has_required && has_a_set
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema() -> SettingsSchema {
        let tones = Choices::Fixed(vec![Choice {
            value: "plain".into(),
            label: "Plain".into(),
        }]);
        SettingsSchema::new(vec![
            Field::text("title", "Title").required(),
            Field::whole_number("limit", "Limit", 1, 200).default(50),
            Field::select("tone", "Tone", tones),
            Field::switch("daily", "Every day"),
        ])
    }

    fn values(value: &Value) -> Map<String, Value> {
        value.as_object().expect("an object").clone()
    }

    #[test]
    fn good_values_have_no_problem() {
        let good =
            values(&json!({ "title": "News", "limit": 200, "tone": "plain", "daily": true }));
        assert_eq!(schema().problems(&good), vec![]);
    }

    #[test]
    fn every_wrong_value_is_named() {
        let bad = values(&json!({ "limit": 1.5, "tone": "loud", "daily": "yes", "other": 1 }));
        let paths: Vec<String> = schema()
            .problems(&bad)
            .into_iter()
            .map(|problem| problem.path)
            .collect();
        assert_eq!(paths, ["title", "limit", "tone", "daily", "other"]);
        assert_eq!(
            schema()
                .problems(&values(&json!({ "title": "x", "limit": 201 })))
                .len(),
            1
        );
    }

    #[test]
    fn a_text_is_counted_as_a_browser_counts_it() {
        let schema = SettingsSchema::new(vec![Field::new(
            "name",
            "Name",
            FieldKind::Text {
                max_length: Some(3),
            },
        )]);
        assert_eq!(schema.problems(&values(&json!({ "name": "abc" }))).len(), 0);
        assert_eq!(
            schema
                .problems(&values(&json!({ "name": "a\u{1F642}b" })))
                .len(),
            1
        );
    }

    #[test]
    fn defaults_fill_what_is_missing() {
        let filled = schema().with_defaults(values(&json!({ "title": "News", "limit": null })));
        assert_eq!(filled["limit"], 50);
        let kept = schema().with_defaults(values(&json!({ "limit": 7 })));
        assert_eq!(kept["limit"], 7);
    }

    #[test]
    fn the_form_is_also_a_json_schema() {
        let schema = schema().json_schema();
        assert_eq!(schema["required"], json!(["title"]));
        assert_eq!(schema["properties"]["limit"]["type"], "integer");
        assert_eq!(schema["properties"]["tone"]["enum"], json!(["plain"]));
        assert_eq!(schema["additionalProperties"], false);
    }

    #[test]
    fn a_whole_number_may_have_one_limit_or_none() {
        let code = Field::whole("locationCode", "Location code");
        let zoom = Field::whole("zoom", "Zoom").at_least(3.0).placeholder("15");
        let schema = SettingsSchema::new(vec![code, zoom.clone()]).json_schema();
        assert_eq!(schema["properties"]["locationCode"]["type"], "integer");
        assert_eq!(schema["properties"]["locationCode"].get("minimum"), None);
        assert_eq!(schema["properties"]["zoom"]["minimum"], 3.0);
        assert_eq!(schema["properties"]["zoom"].get("maximum"), None);
        assert_eq!(zoom.placeholder.as_deref(), Some("15"));
        let text = Field::text("q", "Query").at_least(1.0);
        assert_eq!(text.kind, FieldKind::Text { max_length: None });
    }

    #[test]
    fn plain_choices_show_what_they_store() {
        let Choices::Fixed(choices) = Choices::plain(&["links", "sitemaps"]) else {
            panic!("fixed choices");
        };
        assert_eq!(choices[1].value, "sitemaps");
        assert_eq!(choices[1].label, "sitemaps");
    }

    #[test]
    fn one_of_several_sets_of_credentials_is_enough() {
        let schema = CredentialsSchema::new(vec![
            CredentialField::plain("siteUrl", "Site address"),
            CredentialField::secret("accessToken", "Access token").optional(),
            CredentialField::secret("refreshToken", "Refresh token").optional(),
            CredentialField::secret("clientSecret", "Client secret").optional(),
        ])
        .or_enough(&["accessToken"])
        .or_enough(&["refreshToken", "clientSecret"]);
        let complete = |names: &[&str]| schema.is_complete(&names.iter().copied().collect());
        assert!(complete(&["siteUrl", "accessToken"]));
        assert!(complete(&["siteUrl", "refreshToken", "clientSecret"]));
        assert!(!complete(&["siteUrl", "refreshToken"]));
        assert!(!complete(&["accessToken"]));
    }
}
