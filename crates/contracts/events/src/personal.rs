// SPDX-License-Identifier: Apache-2.0
//! Keeps personal data out of events.
//!
//! An event may leave the installation, stays in the table of events for weeks, and nobody can take it back. So its schema
//! has to show that it holds ids, states, times and numbers. Text is refused, unless it is one of a few written values,
//! has a format that is not text for people, or says with `x-public` why everybody may read it:
//!
//! ```
//! # use schemars::JsonSchema;
//! # use serde::{Deserialize, Serialize};
//! #[derive(Serialize, Deserialize, JsonSchema)]
//! struct RunFinished {
//!     #[schemars(extend("x-public" = "the name of a model is in every catalogue"))]
//!     model: String,
//! }
//! ```

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use crate::EventDecl;

/// The mark on a text that everybody may read. Its value says why.
const PUBLIC: &str = "x-public";

/// Formats of text that say nothing about a person.
const HARMLESS: [&str; 5] = ["uuid", "date-time", "date", "time", "duration"];

/// Words in the name of a field that belongs to a person or is a secret, whatever its type.
const PERSONAL: [&str; 16] = [
    "address",
    "author",
    "avatar",
    "birthday",
    "city",
    "email",
    "firstname",
    "ip",
    "lastname",
    "latitude",
    "longitude",
    "password",
    "phone",
    "secret",
    "token",
    "username",
];

/// Every field of the event that may hold personal data, with what is wrong about it.
#[must_use]
pub fn personal_data(event: &EventDecl) -> Vec<String> {
    let root = event.schema.as_value();
    let mut walk = Walk {
        root,
        entered: BTreeSet::new(),
        found: Vec::new(),
    };
    walk.schema(root, event.event_type.as_str());
    walk.found
}

struct Walk<'a> {
    root: &'a Value,
    /// The named schemas that were looked at, because one can hold itself.
    entered: BTreeSet<&'a str>,
    found: Vec<String>,
}

impl<'a> Walk<'a> {
    fn schema(&mut self, schema: &'a Value, place: &str) {
        let Value::Object(schema) = schema else {
            return self.refuse(place, "can hold anything");
        };
        if let Some(Value::String(reference)) = schema.get("$ref") {
            return self.reference(reference, place);
        }
        if is_public(schema) || schema.contains_key("enum") || schema.contains_key("const") {
            return;
        }
        let choices: Vec<&Value> = ["oneOf", "anyOf", "allOf"]
            .iter()
            .filter_map(|word| schema.get(*word)?.as_array())
            .flatten()
            .collect();
        for choice in &choices {
            self.schema(choice, place);
        }
        let types = types_of(schema);
        if types.is_empty() && choices.is_empty() {
            return self.refuse(place, "can hold anything");
        }
        for name in types {
            match name {
                "string" => self.text(schema, place),
                "array" => self.list(schema, place),
                "object" => self.object(schema, place),
                _ => {}
            }
        }
    }

    fn reference(&mut self, reference: &'a str, place: &str) {
        if !self.entered.insert(reference) {
            return;
        }
        let target = reference.strip_prefix('#');
        match target.and_then(|path| self.root.pointer(path)) {
            Some(schema) => self.schema(schema, place),
            None => self.refuse(place, "points to a schema that is not there"),
        }
    }

    fn text(&mut self, schema: &Map<String, Value>, place: &str) {
        let format = schema.get("format").and_then(Value::as_str);
        if !format.is_some_and(|format| HARMLESS.contains(&format)) {
            self.refuse(
                place,
                "is free text; use an id, a list of values or x-public",
            );
        }
    }

    fn list(&mut self, schema: &'a Map<String, Value>, place: &str) {
        let place = format!("{place}[]");
        let lists = ["items", "prefixItems"];
        let items: Vec<&Value> = lists.iter().filter_map(|word| schema.get(*word)).collect();
        if items.is_empty() {
            return self.refuse(&place, "can hold anything");
        }
        for item in items {
            match item {
                Value::Array(one_by_one) => {
                    for item in one_by_one {
                        self.schema(item, &place);
                    }
                }
                item => self.schema(item, &place),
            }
        }
    }

    fn object(&mut self, schema: &'a Map<String, Value>, place: &str) {
        let fields = schema.get("properties").and_then(Value::as_object);
        for (name, field) in fields.into_iter().flatten() {
            let place = format!("{place}.{name}");
            let is_public = field.as_object().is_some_and(is_public);
            match personal_word(name) {
                Some(word) if !is_public => {
                    self.refuse(&place, &format!("is named like personal data ({word})"));
                }
                _ => self.schema(field, &place),
            }
        }
        // An event is a type, so it writes no field its schema does not name. Only a map says that it has more of them.
        match schema.get("additionalProperties") {
            None | Some(Value::Bool(false)) => {}
            Some(values) => self.schema(values, &format!("{place}.*")),
        }
    }

    fn refuse(&mut self, place: &str, what: &str) {
        self.found.push(format!("{place} {what}"));
    }
}

fn is_public(schema: &Map<String, Value>) -> bool {
    let reason = schema.get(PUBLIC).and_then(Value::as_str);
    reason.is_some_and(|reason| !reason.trim().is_empty())
}

fn types_of(schema: &Map<String, Value>) -> Vec<&str> {
    match schema.get("type") {
        Some(Value::String(one)) => vec![one],
        Some(Value::Array(several)) => several.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

/// The word that makes a name personal. `senderEmail` and `sender_email` are read as two words.
fn personal_word(name: &str) -> Option<&'static str> {
    let mut words = vec![String::new()];
    for letter in name.chars() {
        if letter.is_uppercase() || !letter.is_alphanumeric() {
            words.push(String::new());
        }
        if let Some(word) = words.last_mut()
            && letter.is_alphanumeric()
        {
            word.extend(letter.to_lowercase());
        }
    }
    let pairs = words.windows(2).map(<[String]>::concat);
    let all: BTreeSet<String> = pairs.chain(words.iter().cloned()).collect();
    PERSONAL.into_iter().find(|word| all.contains(*word))
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::EventType;
    use schemars::{JsonSchema, Schema, schema_for};
    use serde::{Deserialize, Serialize};
    use uuid::Uuid;

    use super::*;

    fn problems(schema: Schema) -> Vec<String> {
        personal_data(&EventDecl {
            event_type: EventType::from_static("example.run.finished.v1"),
            description: "A run came to its end.".to_owned(),
            audiences: Vec::new(),
            schema,
        })
    }

    #[derive(Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "snake_case")]
    enum Status {
        Done,
        Failed,
    }

    #[derive(Serialize, Deserialize, JsonSchema)]
    struct Step {
        id: Uuid,
        /// A step has steps.
        steps: Vec<Self>,
    }

    #[derive(Serialize, Deserialize, JsonSchema)]
    struct InOrder {
        run_id: Uuid,
        before: Option<Uuid>,
        status: Status,
        seconds: f64,
        is_last: bool,
        steps: Vec<Step>,
        #[schemars(extend("x-public" = "it is in every catalogue"))]
        model: String,
    }

    #[test]
    fn ids_states_and_numbers_are_in_order() {
        assert_eq!(problems(schema_for!(InOrder)), [] as [String; 0]);
    }

    #[derive(Serialize, Deserialize, JsonSchema)]
    struct Sender {
        sender_email: Uuid,
        #[serde(rename = "ipAddress")]
        ip_address: u32,
    }

    #[derive(Serialize, Deserialize, JsonSchema)]
    struct Leaky {
        title: String,
        note: Option<String>,
        tags: Vec<String>,
        sender: Sender,
        rest: Value,
        more: std::collections::BTreeMap<String, String>,
        #[schemars(extend("x-public" = " "))]
        unexplained: String,
    }

    #[test]
    fn text_and_personal_names_are_refused() {
        let free = "is free text; use an id, a list of values or x-public";
        let event = "example.run.finished.v1";
        assert_eq!(
            problems(schema_for!(Leaky)),
            [
                format!("{event}.more.* {free}"),
                format!("{event}.note {free}"),
                format!("{event}.rest can hold anything"),
                format!("{event}.sender.ipAddress is named like personal data (address)"),
                format!("{event}.sender.sender_email is named like personal data (email)"),
                format!("{event}.tags[] {free}"),
                format!("{event}.title {free}"),
                format!("{event}.unexplained {free}"),
            ]
        );
    }

    #[test]
    fn a_word_inside_another_one_is_not_personal() {
        for harmless in [
            "recipient_count",
            "tokens_used",
            "tip",
            "capacity",
            "shipped",
        ] {
            assert_eq!(personal_word(harmless), None, "{harmless}");
        }
        for personal in ["ip", "clientIp", "first_name", "accessToken", "Phone"] {
            assert!(personal_word(personal).is_some(), "{personal}");
        }
    }
}
