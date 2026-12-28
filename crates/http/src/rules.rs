// SPDX-License-Identifier: Apache-2.0
//! The rules of a type, taken from the schema the API document shows. What the document says is what is checked, so the
//! two cannot differ.

use std::any::TypeId;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use regex::Regex;
use serde_json::{Map, Value, json};
use utoipa::openapi::path::{Parameter, ParameterIn};
use utoipa::openapi::{OpenApi, RefOr, Required, Schema};
use utoipa::{IntoParams, ToSchema};

/// The schema of one type with everything it refers to.
#[derive(Debug, Default)]
pub(crate) struct Rules {
    pub(crate) root: Value,
    named: HashMap<String, Value>,
    patterns: HashMap<String, Regex>,
}

/// The rules of a type never change, so they are worked out once.
static KNOWN: LazyLock<RwLock<HashMap<TypeId, Arc<Rules>>>> = LazyLock::new(RwLock::default);

impl Rules {
    /// Of a request body.
    pub(crate) fn of_body<T: ToSchema + 'static>() -> Arc<Self> {
        known::<T>(|| {
            let mut named = Vec::new();
            T::schemas(&mut named);
            Self::new(as_json(&T::schema()), &named)
        })
    }

    /// Of the values after the question mark.
    pub(crate) fn of_query<T: IntoParams + 'static>() -> Arc<Self> {
        known::<T>(|| Self::new(object_of(&T::into_params(|| Some(ParameterIn::Query))), &[]))
    }

    fn new(root: Value, named: &[(String, RefOr<Schema>)]) -> Self {
        let named = named
            .iter()
            .map(|(name, schema)| (name.clone(), as_json(schema)));
        let mut rules = Self {
            root,
            named: named.collect(),
            patterns: HashMap::new(),
        };
        let mut patterns = Vec::new();
        for schema in rules.named.values().chain([&rules.root]) {
            collect_patterns(schema, &mut patterns);
        }
        for pattern in patterns {
            if let Ok(compiled) = Regex::new(&pattern) {
                rules.patterns.insert(pattern, compiled);
            }
        }
        rules
    }

    /// The schema itself, or the one it refers to.
    pub(crate) fn follow<'a>(&'a self, schema: &'a Value) -> Option<&'a Value> {
        let Some(reference) = schema.get("$ref").and_then(Value::as_str) else {
            return Some(schema);
        };
        let name = reference.rsplit('/').next()?;
        self.follow(self.named.get(name)?)
    }

    /// Whether a text has the form of a pattern. A pattern that cannot be read refuses everything, and the start of a
    /// server finds it.
    pub(crate) fn fits(&self, pattern: &str, text: &str) -> bool {
        let pattern = self.patterns.get(pattern);
        pattern.is_some_and(|pattern| pattern.is_match(text))
    }
}

/// The patterns of a document that are no patterns, for the start of a server.
pub(crate) fn unreadable_patterns(document: &OpenApi) -> Vec<String> {
    let mut patterns = Vec::new();
    let document = serde_json::to_value(document).unwrap_or_default();
    collect_patterns(&document, &mut patterns);
    patterns.sort();
    patterns.dedup();
    let problem = |pattern: &String| {
        let error = Regex::new(pattern).err()?;
        Some(format!("the pattern {pattern} cannot be read: {error}"))
    };
    patterns.iter().filter_map(problem).collect()
}

/// Every pattern of a schema, however deep.
fn collect_patterns(schema: &Value, found: &mut Vec<String>) {
    match schema {
        Value::Object(members) => {
            if let Some(pattern) = members.get("pattern").and_then(Value::as_str) {
                found.push(pattern.to_owned());
            }
            members
                .values()
                .for_each(|member| collect_patterns(member, found));
        }
        Value::Array(items) => items.iter().for_each(|item| collect_patterns(item, found)),
        _ => {}
    }
}

fn known<T: 'static>(make: impl FnOnce() -> Rules) -> Arc<Rules> {
    let id = TypeId::of::<T>();
    let read = KNOWN.read().unwrap_or_else(PoisonError::into_inner);
    if let Some(rules) = read.get(&id) {
        return rules.clone();
    }
    drop(read);
    let rules = Arc::new(make());
    let mut known = KNOWN.write().unwrap_or_else(PoisonError::into_inner);
    known.entry(id).or_insert(rules).clone()
}

fn as_json(schema: &RefOr<Schema>) -> Value {
    serde_json::to_value(schema).unwrap_or(Value::Bool(true))
}

/// Parameters as one object, so they follow the same rules as a body.
fn object_of(parameters: &[Parameter]) -> Value {
    let mut members = Map::new();
    let mut required = Vec::new();
    for parameter in parameters {
        let schema = parameter.schema.as_ref().map_or(Value::Bool(true), as_json);
        members.insert(parameter.name.clone(), schema);
        if matches!(parameter.required, Required::True) {
            required.push(parameter.name.clone());
        }
    }
    json!({ "type": "object", "properties": members, "required": required })
}
