// SPDX-License-Identifier: Apache-2.0
//! The schemas of the document, read as far as a person needs them: which members, which kind, which values.

use serde_json::{Map, Value};

/// References are followed this far. A schema that contains itself ends here.
const DEEPEST: usize = 12;

/// The parts of the document that others point to.
#[derive(Debug, Clone, Default)]
pub(crate) struct Schemas {
    components: Value,
}

/// The kind of a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// A text.
    Text,
    /// A whole number.
    Whole,
    /// A number.
    Number,
    /// Yes or no.
    Switch,
    /// Several values.
    List,
    /// A document with members.
    Object,
    /// Anything.
    Any,
}

/// A member of an object.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Member {
    /// Its name.
    pub(crate) name: String,
    /// Its schema, without references at the top.
    pub(crate) schema: Value,
    /// Whether the object needs it.
    pub(crate) required: bool,
}

impl Schemas {
    /// The schemas of a document.
    pub(crate) fn of(document: &Value) -> Self {
        let components = document.get("components").cloned().unwrap_or_default();
        Self { components }
    }

    /// What a reference points to, or the value itself.
    pub(crate) fn resolved<'a>(&'a self, value: &'a Value) -> &'a Value {
        let mut value = value;
        for _ in 0..DEEPEST {
            let reference = value.get("$ref").and_then(Value::as_str);
            let path = reference.and_then(|text| text.strip_prefix("#/components"));
            let Some(target) = path.and_then(|path| self.components.pointer(path)) else {
                return value;
            };
            value = target;
        }
        value
    }

    /// The schema of a value that may also be nothing: the one that says what it is.
    pub(crate) fn meant<'a>(&'a self, schema: &'a Value) -> &'a Value {
        let mut schema = self.resolved(schema);
        for _ in 0..DEEPEST {
            let mut choices = choices_of(schema)
                .map(|choice| self.resolved(choice))
                .filter(|choice| !is_null(choice));
            let (Some(first), None) = (choices.next(), choices.next()) else {
                return schema;
            };
            schema = first;
        }
        schema
    }

    /// Whether nothing is an allowed value.
    pub(crate) fn takes_null(&self, schema: &Value) -> bool {
        let schema = self.resolved(schema);
        is_null(schema) || choices_of(schema).any(|choice| is_null(self.resolved(choice)))
    }

    /// The kind of a value.
    pub(crate) fn kind(&self, schema: &Value) -> Kind {
        let schema = self.meant(schema);
        let has = |member: &str| schema.get(member).is_some();
        match type_name(schema) {
            Some("string") => Kind::Text,
            Some("integer") => Kind::Whole,
            Some("number") => Kind::Number,
            Some("boolean") => Kind::Switch,
            Some("array") => Kind::List,
            Some("object") => Kind::Object,
            _ if has("properties") || has("allOf") => Kind::Object,
            _ if has("enum") || has("const") => Kind::Text,
            _ => Kind::Any,
        }
    }

    /// The members of an object, those of its parts included.
    pub(crate) fn members(&self, schema: &Value) -> Vec<Member> {
        let mut members = Vec::new();
        self.gather(schema, DEEPEST, &mut members);
        members
    }

    fn gather(&self, schema: &Value, deep: usize, members: &mut Vec<Member>) {
        if deep == 0 {
            return;
        }
        let schema = self.meant(schema);
        for part in listed(schema, "allOf") {
            self.gather(part, deep - 1, members);
        }
        let is_required =
            |name: &str| listed(schema, "required").any(|one| one.as_str() == Some(name));
        let properties = schema.get("properties").and_then(Value::as_object);
        for (name, property) in properties.into_iter().flatten() {
            members.retain(|known| known.name != *name);
            members.push(Member {
                name: name.clone(),
                schema: self.resolved(property).clone(),
                required: is_required(name),
            });
        }
    }

    /// Whether an object also takes members its schema does not name.
    pub(crate) fn is_open(&self, schema: &Value) -> bool {
        match self.meant(schema).get("additionalProperties") {
            Some(Value::Bool(open)) => *open,
            Some(Value::Object(_)) => true,
            _ => self.members(schema).is_empty(),
        }
    }

    /// The values a field is limited to.
    pub(crate) fn choices(&self, schema: &Value) -> Vec<String> {
        let schema = self.meant(schema);
        let one = schema.get("const").into_iter();
        let choices = listed(schema, "enum").chain(one);
        choices.filter(|one| !one.is_null()).map(shown).collect()
    }

    /// The schema of the entries of a list.
    pub(crate) fn entries<'a>(&'a self, schema: &'a Value) -> Option<&'a Value> {
        let entries = self.meant(schema).get("items")?;
        Some(self.resolved(entries))
    }

    /// The words for a kind: `text`, `one of a, b`, `whole number from 1 to 200`, `list of text`.
    pub(crate) fn words(&self, schema: &Value) -> String {
        self.words_at(schema, DEEPEST)
    }

    fn words_at(&self, schema: &Value, deep: usize) -> String {
        let choices = self.choices(schema);
        if !choices.is_empty() {
            return format!("one of {}", choices.join(", "));
        }
        let meant = self.meant(schema);
        match self.kind(schema) {
            Kind::Text => text_words(meant),
            Kind::Whole => format!("whole number{}", range(meant)),
            Kind::Number => format!("number{}", range(meant)),
            Kind::Switch => "true or false".to_owned(),
            Kind::List => match self.entries(schema).filter(|_| deep > 0) {
                Some(entries) => format!("list of {}", self.words_at(entries, deep - 1)),
                None => "list".to_owned(),
            },
            Kind::Object => "JSON object".to_owned(),
            Kind::Any => "any value".to_owned(),
        }
    }
}

fn listed<'a>(schema: &'a Value, member: &str) -> impl Iterator<Item = &'a Value> {
    let list = schema.get(member).and_then(Value::as_array);
    list.into_iter().flatten()
}

/// The schemas of which one has to fit.
fn choices_of(schema: &Value) -> impl Iterator<Item = &Value> {
    listed(schema, "oneOf").chain(listed(schema, "anyOf"))
}

/// The name of the type, the one beside `null` where two are allowed.
fn type_name(schema: &Value) -> Option<&str> {
    let declared = schema.get("type")?;
    let names = declared.as_array().into_iter().flatten();
    let mut names = names.filter_map(Value::as_str);
    let other = names.find(|name| *name != "null");
    declared.as_str().or(other)
}

fn is_null(schema: &Value) -> bool {
    let null = Value::from("null");
    let is_alone = schema.get("type") == Some(&null);
    is_alone || listed(schema, "type").any(|one| *one == null)
}

/// A value as a person types it.
pub(crate) fn shown(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn text_words(schema: &Value) -> String {
    let words = match schema.get("format").and_then(Value::as_str) {
        Some("uuid") => "id",
        Some("date") => "date, such as 2026-12-20",
        Some("date-time") => "time, such as 2026-12-20T09:00:00Z",
        Some("uri" | "url") => "address",
        Some("hostname") => "site, such as example.com",
        Some("email") => "mail address",
        _ => "text",
    };
    let longest = schema.get("maxLength").and_then(Value::as_u64);
    match longest.filter(|_| words == "text") {
        Some(longest) => format!("text of up to {longest} characters"),
        None => words.to_owned(),
    }
}

fn range(schema: &Value) -> String {
    let edge = |name: &str| schema.get(name).filter(|edge| edge.is_number());
    match (edge("minimum"), edge("maximum")) {
        (Some(least), Some(most)) => format!(" from {least} to {most}"),
        (Some(least), None) => format!(", {least} or more"),
        (None, Some(most)) => format!(", {most} or less"),
        (None, None) => String::new(),
    }
}

/// Puts a value at a path in an object, with the objects on the way made.
pub(crate) fn place(object: &mut Map<String, Value>, path: &[String], value: Value) {
    let Some((first, rest)) = path.split_first() else {
        return;
    };
    if rest.is_empty() {
        object.insert(first.clone(), value);
        return;
    }
    let inner = object.entry(first.clone()).or_insert(Value::Null);
    if !inner.is_object() {
        *inner = Value::Object(Map::new());
    }
    if let Some(inner) = inner.as_object_mut() {
        place(inner, rest, value);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn schemas() -> Schemas {
        Schemas::of(&json!({ "components": { "schemas": {
            "State": { "type": "string", "enum": ["draft", "sent"] },
            "Base": {
                "type": "object",
                "required": ["id"],
                "properties": { "id": { "type": "string", "format": "uuid" } },
            },
            "Entry": { "allOf": [
                { "$ref": "#/components/schemas/Base" },
                { "type": "object", "properties": { "state": { "$ref": "#/components/schemas/State" } } },
            ]},
            "Loop": { "$ref": "#/components/schemas/Loop" },
            "Tree": { "type": "array", "items": { "$ref": "#/components/schemas/Tree" } },
        }}}))
    }

    #[test]
    fn members_of_every_part_are_gathered() {
        let schema = json!({ "$ref": "#/components/schemas/Entry" });
        let members = schemas().members(&schema);
        let names: Vec<_> = members
            .iter()
            .map(|one| (one.name.as_str(), one.required))
            .collect();
        assert_eq!(names, [("id", true), ("state", false)]);
        assert_eq!(schemas().kind(&schema), Kind::Object);
    }

    #[test]
    fn a_value_that_may_be_nothing_keeps_its_kind() {
        for schema in [
            json!({ "type": ["integer", "null"], "minimum": 1 }),
            json!({ "anyOf": [{ "type": "integer", "minimum": 1 }, { "type": "null" }] }),
        ] {
            assert_eq!(schemas().kind(&schema), Kind::Whole);
            assert!(schemas().takes_null(&schema));
        }
        assert!(!schemas().takes_null(&json!({ "type": "string" })));
    }

    #[test]
    fn kinds_are_said_in_words() {
        let words = |schema: &Value| schemas().words(schema);
        for (schema, said) in [
            (
                json!({ "$ref": "#/components/schemas/State" }),
                "one of draft, sent",
            ),
            (
                json!({ "type": "integer", "minimum": 1, "maximum": 200 }),
                "whole number from 1 to 200",
            ),
            (
                json!({ "type": "array", "items": { "type": "string" } }),
                "list of text",
            ),
            (json!({ "type": "string", "format": "uuid" }), "id"),
            (json!({}), "any value"),
        ] {
            assert_eq!(words(&schema), said);
        }
    }

    #[test]
    fn a_schema_that_points_to_itself_ends() {
        let schema = json!({ "$ref": "#/components/schemas/Loop" });
        assert_eq!(schemas().kind(&schema), Kind::Any);
        assert_eq!(schemas().members(&schema).len(), 0);
        let tree = schemas().words(&json!({ "$ref": "#/components/schemas/Tree" }));
        assert!(tree.starts_with("list of list of list"));
    }

    #[test]
    fn a_value_is_put_at_its_path() {
        let mut object = Map::new();
        let path = |text: &str| text.split('.').map(str::to_owned).collect::<Vec<_>>();
        place(
            &mut object,
            &path("input.url"),
            json!("https://example.com"),
        );
        place(&mut object, &path("input.maxPages"), json!(5));
        assert_eq!(
            Value::Object(object),
            json!({ "input": { "url": "https://example.com", "maxPages": 5 } })
        );
    }
}
