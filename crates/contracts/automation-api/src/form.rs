// SPDX-License-Identifier: Apache-2.0
//! What a person sets on a start or a step, and how it is compared with what happened.

use std::collections::BTreeMap;
use std::slice::from_ref;

use ever_pinler_catalog_api::{Field, FieldKind, Fields};
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::problem::FieldProblem;
use ever_pinler_core::record::RecordKind;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// What a person set, and what a start or a step gives to the steps behind it: values by their names.
pub type Settings = Map<String, Value>;

/// The form of a start or a step. A page draws it like the inputs of a tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SettingsForm {
    /// The fields, each with a title and its limits.
    pub fields: Fields,
    /// The fields that hold the id of a record, or a list of them. The page lets a person choose by the title of the record
    /// and never asks for an id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub records: BTreeMap<String, KindOfRecord>,
}

/// A kind of record of some module, such as a segment of `people`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KindOfRecord {
    /// The module that owns it.
    pub module: ModuleId,
    /// What it is there.
    pub kind: RecordKind,
}

impl SettingsForm {
    /// Nothing to set.
    #[must_use]
    pub fn none() -> Self {
        Self {
            fields: Fields::none(),
            records: BTreeMap::new(),
        }
    }

    /// With a field that may stay empty.
    #[must_use]
    pub fn with(mut self, name: &str, field: Field) -> Self {
        self.fields.properties.put(name, field);
        self
    }

    /// With a field that has to be filled.
    #[must_use]
    pub fn needs(mut self, name: &str, field: Field) -> Self {
        self.fields.required.push(name.to_owned());
        self.with(name, field)
    }

    /// The field with this name holds a record of this kind.
    #[must_use]
    pub fn from_records(mut self, name: &str, module: ModuleId, kind: RecordKind) -> Self {
        let kind = KindOfRecord { module, kind };
        self.records.insert(name.to_owned(), kind);
        self
    }

    /// What is wrong with these settings, each at the name of its field.
    #[must_use]
    pub fn check(&self, settings: &Settings) -> Vec<FieldProblem> {
        self.fields.problems(settings)
    }

    /// What contradicts itself in the form.
    pub(crate) fn problems(&self) -> Vec<String> {
        let fields = &self.fields.properties;
        let mut problems = Vec::new();
        if self.fields.kind != FieldKind::Object {
            problems.push("its form is no object".to_owned());
        }
        for (name, field) in fields.iter() {
            if field.title.as_deref().is_none_or(str::is_empty) {
                problems.push(format!("the setting {name} has no title"));
            }
        }
        for name in &self.fields.required {
            if !fields.contains(name) {
                problems.push(format!(
                    "it needs the setting {name}, which it does not have"
                ));
            }
        }
        for name in self.records.keys() {
            if !fields.get(name).is_some_and(holds_ids) {
                problems.push(format!("the setting {name} holds no id of a record"));
            }
        }
        problems
    }
}

fn holds_ids(field: &Field) -> bool {
    match (field.kind, &field.items) {
        (FieldKind::String, _) => true,
        (FieldKind::Array, Some(item)) => item.kind == FieldKind::String,
        _ => false,
    }
}

/// Whether what happened is what a person meant. Each setting with a value has to be among the values, and a setting nobody
/// filled takes everything: "somebody joins *Product news*", "somebody joins any audience". Where a setting or a value is a
/// list, one in common is enough. A value that is not known fits no setting.
#[must_use]
pub fn fits(settings: &Settings, values: &Settings) -> bool {
    every_setting(settings, values, false)
}

/// Whether it could be that. A value that is not known before it happens could be the one. An automation that looks for others
/// it may start asks this, so that it finds one too many and never one too few.
#[must_use]
pub fn can_fit(settings: &Settings, values: &Settings) -> bool {
    every_setting(settings, values, true)
}

fn every_setting(settings: &Settings, values: &Settings, when_unknown: bool) -> bool {
    let mut filled = settings.iter().filter(|(_, wanted)| is_filled(wanted));
    filled.all(|(name, wanted)| match values.get(name) {
        Some(value) if is_filled(value) => have_one_in_common(wanted, value),
        _ => when_unknown,
    })
}

fn is_filled(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) => !text.is_empty(),
        Value::Array(entries) => !entries.is_empty(),
        _ => true,
    }
}

fn have_one_in_common(wanted: &Value, value: &Value) -> bool {
    let known = entries(value);
    let mut wanted = entries(wanted).iter();
    wanted.any(|one| known.iter().any(|other| is_same(one, other)))
}

fn entries(value: &Value) -> &[Value] {
    match value {
        Value::Array(entries) => entries,
        one => from_ref(one),
    }
}

/// 80 and 80.0 are one number.
fn is_same(one: &Value, other: &Value) -> bool {
    match (one.as_f64(), other.as_f64()) {
        (Some(one), Some(other)) => one.total_cmp(&other).is_eq(),
        _ => one == other,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn map(json: Value) -> Settings {
        serde_json::from_value(json).expect("an object")
    }

    fn text(title: &str) -> Field {
        Field::new(FieldKind::String, title)
    }

    #[test]
    fn a_setting_is_compared_with_what_happened() {
        let table = [
            (json!({}), json!({}), true, true),
            (
                json!({ "audience": "a1" }),
                json!({ "audience": "a1" }),
                true,
                true,
            ),
            (
                json!({ "audience": "a1" }),
                json!({ "audience": "a2" }),
                false,
                false,
            ),
            (json!({ "audience": "a1" }), json!({}), false, true),
            (
                json!({ "audience": "a1" }),
                json!({ "audience": null }),
                false,
                true,
            ),
            (
                json!({ "audience": "" }),
                json!({ "audience": "a2" }),
                true,
                true,
            ),
            (
                json!({ "audience": [] }),
                json!({ "audience": "a2" }),
                true,
                true,
            ),
            (json!({ "audience": null }), json!({}), true, true),
            (
                json!({ "tag": ["hot", "new"] }),
                json!({ "tag": "new" }),
                true,
                true,
            ),
            (
                json!({ "tag": ["hot", "new"] }),
                json!({ "tag": "old" }),
                false,
                false,
            ),
            (
                json!({ "choice": "yes" }),
                json!({ "choice": ["no", "yes"] }),
                true,
                true,
            ),
            (
                json!({ "choice": ["a", "b"] }),
                json!({ "choice": ["c", "b"] }),
                true,
                true,
            ),
            (
                json!({ "choice": ["a", "b"] }),
                json!({ "choice": ["c"] }),
                false,
                false,
            ),
            (json!({ "line": 80 }), json!({ "line": 80.0 }), true, true),
            (json!({ "line": 80 }), json!({ "line": "80" }), false, false),
            (
                json!({ "above": false }),
                json!({ "above": true }),
                false,
                false,
            ),
            (
                json!({ "line": 80, "above": true }),
                json!({ "line": 80 }),
                false,
                true,
            ),
            (
                json!({ "line": 80, "above": true }),
                json!({ "line": 60 }),
                false,
                false,
            ),
        ];
        for (settings, values, is_it, could_be) in table {
            let told = format!("{settings} and {values}");
            let (settings, values) = (map(settings), map(values));
            assert_eq!(fits(&settings, &values), is_it, "{told}");
            assert_eq!(can_fit(&settings, &values), could_be, "{told}");
        }
    }

    #[test]
    fn a_form_says_what_is_wrong_with_settings_at_their_field() {
        let people = ModuleId::from_static("people");
        let form = SettingsForm::none()
            .needs("segment", text("Segment"))
            .with("note", text("Note"))
            .from_records("segment", people, RecordKind::from_static("segment"));
        assert_eq!(form.problems(), [] as [&str; 0]);
        assert_eq!(form.check(&map(json!({ "segment": "s1" }))), []);
        let wrong = form.check(&map(json!({ "note": 7, "more": 1 })));
        let told: Vec<(&str, &str)> = wrong
            .iter()
            .map(|one| (&*one.path, &*one.message))
            .collect();
        let expected = [
            ("segment", "is missing"),
            ("note", "must be a text"),
            ("more", "is not known here"),
        ];
        for one in expected {
            assert!(told.contains(&one), "{one:?} is not in {told:?}");
        }
        let json = serde_json::to_string(&form).expect("JSON");
        let back: SettingsForm = serde_json::from_str(&json).expect("the same form");
        assert_eq!(back, form);
    }

    #[test]
    fn a_form_that_contradicts_itself_is_told() {
        let people = ModuleId::from_static("people");
        let segment = RecordKind::from_static("segment");
        let mut form = SettingsForm::none()
            .with("count", Field::new(FieldKind::Integer, "How many"))
            .with("quiet", Field::new(FieldKind::String, ""))
            .from_records("count", people.clone(), segment.clone())
            .from_records("other", people, segment);
        form.fields.required.push("gone".to_owned());
        let expected = [
            "the setting quiet has no title",
            "it needs the setting gone, which it does not have",
            "the setting count holds no id of a record",
            "the setting other holds no id of a record",
        ];
        assert_eq!(form.problems(), expected);
    }
}
