// SPDX-License-Identifier: Apache-2.0
//! The shape the old provider list had, read and written, so the list a person and an agent read stays the same and an
//! operator module of the old kind still describes itself.
//!
//! An old field is `{ name, label, type, required?, options?, placeholder?, step?, min?, max? }`; an old operation is
//! `{ metered?, metering?, sampleFields?, description, fields }`; an old credential field is
//! `{ name, label, secret, required? }`. `metered: false` reads as free and is written as nothing, as every built-in
//! provider wrote it.

use ever_pinler_plugin_api::manifest::{Manifest, Metering, Offer};
use ever_pinler_plugin_api::settings::{
    Choices, CredentialField, Field, FieldKind, SettingsSchema,
};
use serde_json::{Map, Value, json};

const FIELD_MEMBERS: &[&str] = &[
    "name",
    "label",
    "type",
    "required",
    "options",
    "placeholder",
    "step",
    "min",
    "max",
];
const OPERATION_MEMBERS: &[&str] = &[
    "metered",
    "metering",
    "sampleFields",
    "description",
    "fields",
];
const CREDENTIAL_MEMBERS: &[&str] = &["name", "label", "secret", "required"];

fn object<'a>(value: &'a Value, what: &str) -> Result<&'a Map<String, Value>, String> {
    value
        .as_object()
        .ok_or_else(|| format!("{what} is no object"))
}

fn only(members: &Map<String, Value>, allowed: &[&str], what: &str) -> Result<(), String> {
    let unknown = members.keys().find(|key| !allowed.contains(&key.as_str()));
    unknown.map_or(Ok(()), |key| {
        Err(format!("{what} has the unknown member {key}"))
    })
}

fn text(members: &Map<String, Value>, name: &str, what: &str) -> Result<String, String> {
    let found = members.get(name).and_then(Value::as_str);
    found
        .map(str::to_owned)
        .ok_or_else(|| format!("{what} has no text {name}"))
}

fn flag(members: &Map<String, Value>, name: &str, what: &str) -> Result<Option<bool>, String> {
    match members.get(name) {
        None => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(format!("{what}: {name} is neither true nor false")),
    }
}

fn limit(members: &Map<String, Value>, name: &str, what: &str) -> Result<Option<f64>, String> {
    match members.get(name) {
        None => Ok(None),
        Some(value) => value
            .as_f64()
            .map(Some)
            .ok_or_else(|| format!("{what}: {name} is no number")),
    }
}

fn number_kind(members: &Map<String, Value>, what: &str) -> Result<FieldKind, String> {
    let step = members.get("step");
    let whole = match step {
        None => true,
        Some(Value::String(any)) if any == "any" => false,
        Some(_) => return Err(format!("{what}: a step is \"any\" or nothing")),
    };
    Ok(FieldKind::Number {
        minimum: limit(members, "min", what)?,
        maximum: limit(members, "max", what)?,
        whole,
    })
}

fn select_kind(members: &Map<String, Value>, what: &str) -> Result<FieldKind, String> {
    let options = members.get("options").and_then(Value::as_array);
    let options = options.ok_or_else(|| format!("{what}: a select has options"))?;
    let values: Option<Vec<&str>> = options.iter().map(Value::as_str).collect();
    let values = values.ok_or_else(|| format!("{what}: every option is a text"))?;
    Ok(FieldKind::Select {
        choices: Choices::plain(&values),
    })
}

/// A field of the old shape.
///
/// # Errors
///
/// When it is not one: the sentence names what is wrong.
pub fn field_from_old(old: &Value) -> Result<Field, String> {
    let members = object(old, "a field")?;
    let name = text(members, "name", "a field")?;
    let what = format!("the field {name}");
    only(members, FIELD_MEMBERS, &what)?;
    let label = text(members, "label", &what)?;
    let kind = match text(members, "type", &what)?.as_str() {
        "text" => FieldKind::Text { max_length: None },
        "textarea" => FieldKind::Textarea { max_length: None },
        "number" => number_kind(members, &what)?,
        "select" => select_kind(members, &what)?,
        other => return Err(format!("{what} has the unknown type {other}")),
    };
    let mut field = Field::text(name, label);
    field.kind = kind;
    let required = flag(members, "required", &what)?;
    field.required = required == Some(true);
    field.says_optional = required == Some(false);
    let placeholder = members.get("placeholder").and_then(Value::as_str);
    field.placeholder = placeholder.map(str::to_owned);
    Ok(field)
}

/// A number as the old list wrote it: a whole number without a point.
fn old_number(number: f64) -> Value {
    let is_whole = number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0;
    if is_whole {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a whole number below 2 to the 53, so it has no fraction to lose"
        )]
        let whole = number as i64;
        return Value::from(whole);
    }
    Value::from(number)
}

/// A field in the old shape. A list the host fills is written with the choices it has now.
#[must_use]
pub fn old_field(field: &Field, host_list: &dyn Fn(&str) -> Vec<String>) -> Value {
    let mut old = Map::new();
    old.insert("name".to_owned(), Value::from(field.name.clone()));
    old.insert("label".to_owned(), Value::from(field.label.clone()));
    let kind = match &field.kind {
        FieldKind::Text { .. } => "text",
        FieldKind::Textarea { .. } => "textarea",
        FieldKind::Number { .. } => "number",
        FieldKind::Switch => "switch",
        FieldKind::Select { .. } => "select",
    };
    old.insert("type".to_owned(), Value::from(kind));
    if field.required {
        old.insert("required".to_owned(), Value::Bool(true));
    }
    if field.says_optional {
        old.insert("required".to_owned(), Value::Bool(false));
    }
    if let FieldKind::Select { choices } = &field.kind {
        let values = match choices {
            Choices::Fixed(fixed) => fixed.iter().map(|choice| choice.value.clone()).collect(),
            Choices::FromHost(list) => host_list(list),
        };
        old.insert("options".to_owned(), Value::from(values));
    }
    if let Some(placeholder) = &field.placeholder {
        old.insert("placeholder".to_owned(), Value::from(placeholder.clone()));
    }
    if let FieldKind::Number {
        minimum,
        maximum,
        whole,
    } = &field.kind
    {
        if !whole {
            old.insert("step".to_owned(), Value::from("any"));
        }
        if let Some(minimum) = minimum {
            old.insert("min".to_owned(), old_number(*minimum));
        }
        if let Some(maximum) = maximum {
            old.insert("max".to_owned(), old_number(*maximum));
        }
    }
    Value::Object(old)
}

fn metering_from_old(members: &Map<String, Value>, what: &str) -> Result<Metering, String> {
    let metered = flag(members, "metered", what)?.unwrap_or(false);
    let per_call = match members.get("metering") {
        None => false,
        Some(Value::String(kind)) if kind == "per-call" => true,
        Some(_) => return Err(format!("{what}: metering is \"per-call\" or nothing")),
    };
    match (metered, per_call) {
        (true, true) => Ok(Metering::PerCall),
        (true, false) => Ok(Metering::PerRun),
        (false, false) => Ok(Metering::Free),
        (false, true) => Err(format!("{what} is counted per call and not metered")),
    }
}

/// An operation of the old shape, under its capability key.
///
/// # Errors
///
/// When it is not one: the sentence names what is wrong.
pub fn offer_from_old(key: &str, old: &Value) -> Result<Offer, String> {
    let what = format!("the operation {key}");
    let members = object(old, &what)?;
    only(members, OPERATION_MEMBERS, &what)?;
    let description = text(members, "description", &what)?;
    let fields = members.get("fields").and_then(Value::as_array);
    let fields = fields.ok_or_else(|| format!("{what} has no fields"))?;
    let fields: Result<Vec<Field>, String> = fields.iter().map(field_from_old).collect();
    let samples = members.get("sampleFields").and_then(Value::as_array);
    let samples: Vec<String> = samples
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let mut offer = Offer::new(key, description).metering(metering_from_old(members, &what)?);
    offer.fields = SettingsSchema::new(fields?);
    offer.sample_fields = samples;
    Ok(offer)
}

/// An operation in the old shape.
#[must_use]
pub fn old_operation(offer: &Offer, host_list: &dyn Fn(&str) -> Vec<String>) -> Value {
    let mut old = Map::new();
    if offer.metering != Metering::Free {
        old.insert("metered".to_owned(), Value::Bool(true));
    }
    if offer.metering == Metering::PerCall {
        old.insert("metering".to_owned(), Value::from("per-call"));
    }
    if !offer.sample_fields.is_empty() {
        old.insert(
            "sampleFields".to_owned(),
            Value::from(offer.sample_fields.clone()),
        );
    }
    old.insert(
        "description".to_owned(),
        Value::from(offer.description.clone()),
    );
    let fields = offer
        .fields
        .fields
        .iter()
        .map(|field| old_field(field, host_list));
    old.insert("fields".to_owned(), Value::Array(fields.collect()));
    Value::Object(old)
}

/// A credential field of the old shape.
///
/// # Errors
///
/// When it is not one: the sentence names what is wrong.
pub fn credential_from_old(old: &Value) -> Result<CredentialField, String> {
    let members = object(old, "a credential field")?;
    let name = text(members, "name", "a credential field")?;
    let what = format!("the credential field {name}");
    only(members, CREDENTIAL_MEMBERS, &what)?;
    let label = text(members, "label", &what)?;
    let secret = flag(members, "secret", &what)?.unwrap_or(false);
    let required = flag(members, "required", &what)?.unwrap_or(false);
    let field = CredentialField::secret(name, label);
    Ok(CredentialField {
        secret,
        required,
        ..field
    })
}

/// A credential field in the old shape.
#[must_use]
pub fn old_credential(field: &CredentialField) -> Value {
    let mut old = json!({ "name": field.name, "label": field.label, "secret": field.secret });
    if field.required {
        old["required"] = Value::Bool(true);
    }
    old
}

/// A provider as the old list described it: id, name, capabilities, whether it is configured, credential fields and
/// operations, from the offers of `research.provider@1` in its manifest.
#[must_use]
pub fn old_provider(
    manifest: &Manifest,
    configured: bool,
    host_list: &dyn Fn(&str) -> Vec<String>,
) -> Value {
    let contract = <dyn crate::ResearchProvider as ever_pinler_core::contract::Contract>::CONTRACT;
    let provided = manifest
        .provides
        .iter()
        .filter(|one| one.contract == contract);
    let offers: Vec<&Offer> = provided.flat_map(|one| one.offers.iter()).collect();
    let capabilities: Vec<&str> = offers.iter().map(|offer| offer.key.as_str()).collect();
    let mut operations = Map::new();
    for offer in &offers {
        operations.insert(offer.key.clone(), old_operation(offer, host_list));
    }
    let credentials: Vec<Value> = manifest
        .credentials
        .fields
        .iter()
        .map(old_credential)
        .collect();
    json!({
        "id": manifest.saved_id(),
        "name": manifest.title,
        "capabilities": capabilities,
        "configured": configured,
        "credentialFields": credentials,
        "operations": operations,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn rules(list: &str) -> Vec<String> {
        assert_eq!(list, "page-rules.opt-in");
        vec!["structured-page-evidence".to_owned()]
    }

    /// Two operations as the old list wrote them, every member of the old shape among them.
    fn written_by_the_old_list() -> [(&'static str, Value); 2] {
        let audit = json!({
            "sampleFields": ["html"],
            "description": "Inspect public pages, optionally using XML sitemaps for discovery, or analyze a saved HTML snapshot.",
            "fields": [
                { "name": "url", "label": "Starting URL", "type": "text", "required": false },
                { "name": "html", "label": "HTML snapshot (optional)", "type": "textarea" },
                { "name": "maxPages", "label": "Maximum pages (1\u{2013}50)", "type": "number", "min": 1, "max": 50 },
                { "name": "discovery", "label": "Page discovery", "type": "select", "options": ["links", "sitemaps"] },
            ]
        });
        let grid = json!({
            "metered": true,
            "metering": "per-call",
            "description": "Check local rankings at points around a place.",
            "fields": [
                { "name": "keyword", "label": "Keyword", "type": "text", "required": true, "placeholder": "hair salon" },
                { "name": "latitude", "label": "Latitude", "type": "number", "step": "any", "min": -90, "max": 90 },
            ]
        });
        [("audit", audit), ("local-grid", grid)]
    }

    #[test]
    fn an_old_operation_reads_and_writes_back_member_for_member() {
        for (key, old) in written_by_the_old_list() {
            let offer = offer_from_old(key, &old).expect("an operation");
            assert_eq!(old_operation(&offer, &rules), old, "{key}");
        }
        let (_, grid) = &written_by_the_old_list()[1];
        let offer = offer_from_old("local-grid", grid).expect("an operation");
        assert_eq!(offer.metering, Metering::PerCall);
        let latitude = &offer.fields.fields[1];
        let expected = FieldKind::Number {
            minimum: Some(-90.0),
            maximum: Some(90.0),
            whole: false,
        };
        assert_eq!(latitude.kind, expected);
    }

    #[test]
    fn a_list_the_host_fills_is_written_with_its_choices() {
        let mut field = Field::select(
            "pageRule",
            "Optional page rule",
            Choices::FromHost("page-rules.opt-in".into()),
        );
        field.required = false;
        let expected = json!({
            "name": "pageRule", "label": "Optional page rule", "type": "select", "options": ["structured-page-evidence"]
        });
        assert_eq!(old_field(&field, &rules), expected);
    }

    #[test]
    fn what_the_old_shape_never_had_is_refused_by_name() {
        let refusals = [
            (
                json!({ "name": "a", "label": "A", "type": "date" }),
                "the field a has the unknown type date",
            ),
            (
                json!({ "name": "a", "label": "A", "type": "text", "hint": "x" }),
                "the field a has the unknown member hint",
            ),
            (
                json!({ "name": "a", "label": "A", "type": "number", "step": 2 }),
                "the field a: a step is \"any\" or nothing",
            ),
            (
                json!({ "name": "a", "label": "A", "type": "select" }),
                "the field a: a select has options",
            ),
        ];
        for (old, sentence) in refusals {
            assert_eq!(field_from_old(&old), Err(sentence.to_owned()));
        }
        let unmetered = json!({ "metering": "per-call", "description": "d", "fields": [] });
        let refused = offer_from_old("rank", &unmetered).expect_err("per call, not metered");
        assert_eq!(
            refused,
            "the operation rank is counted per call and not metered"
        );
        let free = json!({ "metered": false, "description": "Read a test capture", "fields": [] });
        let offer = offer_from_old("rank", &free).expect("free");
        assert_eq!(
            old_operation(&offer, &rules),
            json!({ "description": "Read a test capture", "fields": [] })
        );
    }

    #[test]
    fn a_credential_field_keeps_its_secret_mark_and_its_required_mark() {
        let olds = [
            json!({ "name": "apiKey", "label": "API key", "secret": true, "required": true }),
            json!({ "name": "login", "label": "API login", "secret": false, "required": true }),
            json!({ "name": "model", "label": "Model", "secret": false }),
        ];
        for old in olds {
            let field = credential_from_old(&old).expect("a credential field");
            assert_eq!(old_credential(&field), old);
        }
    }
}
