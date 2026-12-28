// SPDX-License-Identifier: Apache-2.0
//! An example of an operation that a person can copy and change.

use serde_json::Value;

use super::fields::kebab;
use super::operation::{Field, Operation};
use super::schema::{Kind, Member, Schemas, shown};

const ID: &str = "3f1c2a9e-5b7d-4c1e-9a64-2d8f0b6e7c15";

/// The command for an operation with every value it needs.
pub(crate) fn command(operation: &Operation, schemas: &Schemas) -> String {
    let mut words = vec![format!("pinler api {}", kebab(&operation.name))];
    for field in operation.fields.iter().filter(|field| field.required) {
        let is_project = operation.is_in_project() && field.name == "id";
        words.push(if is_project {
            "--project example.com".to_owned()
        } else {
            flag(&field.name, &of_field(field, schemas))
        });
    }
    for member in needed_members(operation, schemas) {
        words.extend(member_flags(&member, schemas));
    }
    words.join(" ")
}

/// The members an example shows: those that are needed, or else the first one, when a document is needed.
fn needed_members(operation: &Operation, schemas: &Schemas) -> Vec<Member> {
    let body = operation.body.iter();
    let members: Vec<Member> = body.flat_map(|body| schemas.members(body)).collect();
    let needed: Vec<Member> = members.iter().filter(|one| one.required).cloned().collect();
    if needed.is_empty() && operation.needs_body {
        return members.into_iter().take(1).collect();
    }
    needed
}

fn member_flags(member: &Member, schemas: &Schemas) -> Vec<String> {
    let inner = schemas.members(&member.schema).into_iter();
    let inner: Vec<Member> = inner.filter(|inner| inner.required).collect();
    let is_object = schemas.kind(&member.schema) == Kind::Object;
    if !is_object || inner.is_empty() {
        let value = value(&member.name, &member.schema, schemas);
        return vec![flag(&member.name, &value)];
    }
    let flags = inner.iter().map(|inner| {
        let name = format!("{}.{}", kebab(&member.name), kebab(&inner.name));
        flag(&name, &value(&inner.name, &inner.schema, schemas))
    });
    flags.collect()
}

fn flag(name: &str, value: &str) -> String {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "-_.:/@".contains(letter);
    let name = kebab(name);
    if !value.is_empty() && value.chars().all(is_plain) {
        return format!("--{name} {value}");
    }
    format!("--{name} '{value}'")
}

fn of_field(field: &Field, schemas: &Schemas) -> String {
    value(&field.name, &field.schema, schemas)
}

/// A value that fits: the one the document gives, or one made from the kind and the name.
fn value(name: &str, schema: &Value, schemas: &Schemas) -> String {
    let meant = schemas.meant(schema);
    let given = meant
        .get("example")
        .or_else(|| meant.pointer("/examples/0"));
    if let Some(given) = given.or_else(|| meant.get("default")) {
        return shown(given);
    }
    if let Some(first) = schemas.choices(schema).into_iter().next() {
        return first;
    }
    match schemas.kind(schema) {
        Kind::Whole | Kind::Number => {
            let least = meant.get("minimum").filter(|least| least.is_number());
            least.map_or_else(|| "1".to_owned(), shown)
        }
        Kind::Switch => "true".to_owned(),
        Kind::List => schemas
            .entries(schema)
            .map_or_else(|| "one".to_owned(), |entries| value(name, entries, schemas)),
        Kind::Object => "{}".to_owned(),
        Kind::Text | Kind::Any => text(name, meant),
    }
}

fn text(name: &str, schema: &Value) -> String {
    let name = kebab(name);
    let has = |part: &str| name.split('-').any(|word| word == part);
    match schema.get("format").and_then(Value::as_str) {
        Some("uuid") => return ID.to_owned(),
        Some("date") => return "2026-12-20".to_owned(),
        Some("date-time") => return "2026-12-20T09:00:00Z".to_owned(),
        Some("uri" | "url") => return "https://example.com/".to_owned(),
        Some("email") => return "ada@example.com".to_owned(),
        _ => {}
    }
    let value = match () {
        () if has("id") => ID,
        () if has("url") => "https://example.com/",
        () if has("domain") => "example.com",
        () if has("email") => "ada@example.com",
        () if has("name") => "Example",
        () => "text",
    };
    value.to_owned()
}

#[cfg(test)]
mod tests {
    use super::super::fields::read;
    use super::super::operation::tests::old;
    use super::*;

    #[test]
    fn an_example_shows_what_is_needed() {
        let document = old();
        let show = |name: &str| command(document.named(name).expect(name), &document.schemas);
        let run = show("getRun");
        assert_eq!(
            run,
            format!("pinler api get-run --project example.com --run-id {ID}")
        );
        assert!(show("createProject").contains("--domain example.com"));
    }

    #[test]
    fn every_example_is_one_the_program_takes() {
        let document = old();
        for operation in &document.operations {
            let example = command(operation, &document.schemas);
            let words = example.split(" --").skip(1).flat_map(|word| {
                let (name, value) = word.split_once(' ').expect("a value");
                let value = value.trim_matches('\'');
                [format!("--{name}"), value.to_owned()]
            });
            let words: Vec<String> = words.collect();
            let read = read(operation, &document.schemas, &words);
            assert!(read.is_ok(), "{example}: {read:?}");
        }
    }
}
