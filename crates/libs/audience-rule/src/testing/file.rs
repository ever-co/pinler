// SPDX-License-Identifier: Apache-2.0
//! The file of cases: made-up people, rules, and who fits each. The answers were not made with this library.

use std::collections::BTreeMap;

use ever_pinler_core::name::DeclName;
use ever_pinler_people_api::{FactValue, FieldKind, InText, OwnFields, PersonField, Rule};
use serde::Deserialize;
use serde_json::{Value, json};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{FakePerson, own_field};
use crate::{Fields, KnownValue, Named};

const CASES: &str = include_str!("../../fixtures/cases.json");

/// The whole file.
#[derive(Debug, Clone, Deserialize)]
pub struct File {
    /// The time at which the answers are right.
    #[serde(with = "time::serde::rfc3339")]
    pub now: OffsetDateTime,
    /// The ids of what a field is about, by the word that stands behind its name.
    pub about: BTreeMap<String, Uuid>,
    /// The names of tags and audiences, by their id.
    pub names: BTreeMap<String, String>,
    /// The fields the parts declare.
    pub fields: Vec<PersonField>,
    /// 70 people.
    pub people: Vec<Person>,
    /// 95 rules.
    pub cases: Vec<Case>,
}

/// A made-up person.
#[derive(Debug, Clone, Deserialize)]
pub struct Person {
    /// Their name, which no other one of the file has.
    pub name: String,
    /// The values of each field, such as `subscribers.status/product-news`.
    pub facts: BTreeMap<String, Vec<Value>>,
}

/// A rule with its answers.
#[derive(Debug, Clone, Deserialize)]
pub struct Case {
    /// The rule in words.
    pub sentence: String,
    /// The rule.
    pub rule: Rule,
    /// The names of those who fit it.
    pub people: Vec<String>,
}

impl Person {
    /// Whether their address is known: whoever got a mail has one.
    #[must_use]
    pub fn has_address(&self) -> bool {
        self.facts.contains_key("people.last-mail")
    }
}

impl File {
    /// Reads the file.
    #[must_use]
    pub fn read() -> Self {
        serde_json::from_str(CASES).expect("the file of cases")
    }

    /// The fields a rule can ask.
    #[must_use]
    pub fn fields(&self) -> Fields {
        Fields::new(self.fields.clone())
    }

    /// The same fields the other way: `people` keeps its own, and every other part answers for its fields itself. The rules
    /// have the same answers.
    #[must_use]
    pub fn kept_by_modules(&self) -> (Fields, Vec<OwnFields>) {
        let (people, others): (Vec<_>, Vec<_>) = self
            .fields
            .iter()
            .cloned()
            .partition(|field| field.name.module() == "people");
        let mut modules: BTreeMap<String, Vec<PersonField>> = BTreeMap::new();
        for field in others {
            let kept = modules.entry(field.name.module().to_owned()).or_default();
            // What stands in a text to somebody is a fact.
            kept.push(PersonField {
                in_text: InText::Never,
                ..field
            });
        }
        let modules = modules.into_iter().map(|(module, fields)| {
            let name: DeclName = format!("{module}.fields").parse().expect("a name");
            let fields = fields.into_iter().map(own_field).collect();
            OwnFields { name, fields }
        });
        (Fields::new(people), modules.collect())
    }

    /// Somebody of the file for [`FakeAudience`](super::FakeAudience).
    #[must_use]
    pub fn person(&self, person: &Person) -> FakePerson {
        FakePerson {
            has_address: person.has_address(),
            example: false,
            known: self.known(person),
        }
    }

    /// What a rule can ask about somebody.
    #[must_use]
    pub fn known(&self, person: &Person) -> Vec<KnownValue> {
        let facts = person.facts.iter();
        let facts = facts.flat_map(|(name, values)| values.iter().map(move |value| (name, value)));
        facts.map(|(name, value)| self.fact(name, value)).collect()
    }

    fn fact(&self, name: &str, value: &Value) -> KnownValue {
        let (name, about) = name
            .split_once('/')
            .map_or((name, None), |(name, about)| (name, Some(about)));
        let field = self.fields.iter().find(|one| one.name.as_str() == name);
        let field = field.expect("a declared field");
        let word = match field.kind {
            FieldKind::Text => "text",
            FieldKind::Number | FieldKind::Cents | FieldKind::Score => "number",
            FieldKind::Day => "day",
            FieldKind::YesOrNo => "yes-or-no",
            FieldKind::Choice(_) | FieldKind::Id => "choice",
        };
        let value: FactValue = serde_json::from_value(json!({ word: value })).expect("a value");
        assert_eq!(field.refuses(&value), None, "{name}");
        KnownValue {
            field: field.name.clone(),
            about: about.map(|about| self.about[about]),
            value,
        }
    }

    /// The name of a tag or an audience, as a part would look it up.
    #[must_use]
    pub fn name(&self, _: &PersonField, named: Named<'_>) -> Option<String> {
        let key = match named {
            Named::Value(value) => value.to_owned(),
            Named::About(id) => id.to_string(),
        };
        self.names.get(&key).cloned()
    }
}
