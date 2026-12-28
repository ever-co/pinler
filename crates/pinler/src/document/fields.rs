// SPDX-License-Identifier: Apache-2.0
//! From what a person typed behind an operation to the values of its request.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::operation::{Operation, Place, closest, plain};
use super::schema::{Kind, Schemas, place};
use crate::base::failure::{Failure, Outcome};
use crate::base::files;

/// The flag that names the project of an operation.
pub(crate) const PROJECT: &str = "project";

/// What was typed, sorted.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Input {
    /// The values of the path by name.
    pub(crate) path: BTreeMap<String, String>,
    /// The values of the query.
    pub(crate) query: Vec<(String, String)>,
    /// The values of the headers.
    pub(crate) headers: Vec<(String, String)>,
    /// The document to send.
    pub(crate) body: Option<Value>,
    /// The project, by its name, site or id.
    pub(crate) project: Option<String>,
    /// Whether every page is wanted.
    pub(crate) all: bool,
    /// Whether the request is only shown.
    pub(crate) dry_run: bool,
}

/// Where a typed value goes.
enum Target {
    Place(Place, String, Value),
    Member(Vec<String>, Value),
}

/// Reads what was typed behind the name of `operation`.
pub(crate) fn read(operation: &Operation, schemas: &Schemas, typed: &[String]) -> Outcome<Input> {
    let mut reader = Reader {
        operation,
        schemas,
        input: Input::default(),
        members: Map::new(),
        alone: Vec::new(),
    };
    let mut rest = typed.iter().map(String::as_str);
    while let Some(word) = rest.next() {
        reader.word(word, &mut rest)?;
    }
    reader.finish()
}

struct Reader<'a> {
    operation: &'a Operation,
    schemas: &'a Schemas,
    input: Input,
    members: Map<String, Value>,
    alone: Vec<String>,
}

impl Reader<'_> {
    fn word<'b>(
        &mut self,
        word: &str,
        rest: &mut (impl Iterator<Item = &'b str> + Clone),
    ) -> Outcome {
        let Some(flag) = word.strip_prefix("--") else {
            self.alone.push(word.to_owned());
            return Ok(());
        };
        if flag.is_empty() {
            self.alone.extend(rest.map(str::to_owned));
            return Ok(());
        }
        let (name, value) = match flag.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (flag, None),
        };
        match name {
            "all" if self.operation.has_pages() => self.input.all = true,
            "dry-run" => self.input.dry_run = true,
            "document" => {
                let text = files::text_of(&needed(name, value, rest)?)?;
                self.body(&text)?;
            }
            "field" => {
                let (name, value) = pair(name, &needed(name, value, rest)?)?;
                self.value(&name, value)?;
            }
            "from-file" => {
                let (name, path) = pair(name, &needed(name, value, rest)?)?;
                self.value(&name, files::text_of(&path)?)?;
            }
            PROJECT if self.operation.is_in_project() => {
                self.input.project = Some(needed(name, value, rest)?);
            }
            _ => self.flag(name, value, rest)?,
        }
        Ok(())
    }

    fn flag<'b>(
        &mut self,
        name: &str,
        value: Option<String>,
        rest: &mut (impl Iterator<Item = &'b str> + Clone),
    ) -> Outcome {
        let target = self.target(name)?;
        let is_switch = self.schemas.kind(target.schema()) == Kind::Switch;
        let next = rest.clone().next();
        let is_set_alone = is_switch && value.is_none() && !next.is_some_and(is_switch_word);
        let value = if is_set_alone {
            "true".to_owned()
        } else {
            needed(name, value, rest)?
        };
        self.put(name, target, value)
    }

    fn value(&mut self, name: &str, value: String) -> Outcome {
        let target = self.target(name)?;
        self.put(name, target, value)
    }

    fn put(&mut self, flag: &str, target: Target, value: String) -> Outcome {
        match target {
            Target::Place(Place::Path, name, _) => {
                self.input.path.insert(name, value);
            }
            Target::Place(Place::Query, name, schema) => {
                let value = self.checked(flag, &schema, value)?;
                self.input.query.push((name, value));
            }
            Target::Place(Place::Header, name, _) => self.input.headers.push((name, value)),
            Target::Member(path, schema) => {
                let value = self
                    .schemas
                    .value(&schema, &value)
                    .map_err(|reason| wrong(self.operation, flag, &reason))?;
                let value = self.with_earlier(&path, &schema, value);
                place(&mut self.members, &path, value);
            }
        }
        Ok(())
    }

    /// A value of the query as the server takes it, in the writing of the document.
    fn checked(&self, flag: &str, schema: &Value, value: String) -> Outcome<String> {
        let entries = match self.schemas.kind(schema) {
            Kind::List => self.schemas.entries(schema).unwrap_or(schema),
            _ => schema,
        };
        match self.schemas.value(entries, &value) {
            Ok(Value::String(text)) => Ok(text),
            Ok(_) => Ok(value),
            Err(reason) => Err(wrong(self.operation, flag, &reason)),
        }
    }

    /// A flag that is given twice adds to its list.
    fn with_earlier(&self, path: &[String], schema: &Value, value: Value) -> Value {
        if self.schemas.kind(schema) != Kind::List {
            return value;
        }
        let first = path.first().and_then(|name| self.members.get(name));
        let earlier = path
            .iter()
            .skip(1)
            .fold(first, |inner, name| inner?.get(name));
        match (earlier, value) {
            (Some(Value::Array(earlier)), Value::Array(more)) => {
                let mut all = earlier.clone();
                all.extend(more);
                Value::Array(all)
            }
            (_, value) => value,
        }
    }

    fn body(&mut self, text: &str) -> Outcome {
        let document: Value = serde_json::from_str(text).map_err(|error| {
            Failure::usage(format!("What --document names is not JSON: {error}"))
        })?;
        let Value::Object(members) = document else {
            return Err(Failure::usage(
                "What --document names must hold a JSON object.",
            ));
        };
        // Flags win over the document, wherever they stand.
        let typed = std::mem::replace(&mut self.members, members);
        merge(&mut self.members, typed);
        Ok(())
    }

    fn target(&self, name: &str) -> Outcome<Target> {
        let wanted = plain(name);
        let known = self.operation.fields.iter();
        let mut known = known.filter(|field| plain(&field.name) == wanted);
        if let Some(field) = known.next() {
            let schema = field.schema.clone();
            return Ok(Target::Place(field.place, field.name.clone(), schema));
        }
        let body = self.operation.body.as_ref();
        let member = body.and_then(|body| self.member(body, name));
        member.map_or_else(
            || Err(self.unknown(name)),
            |(path, schema)| Ok(Target::Member(path, schema)),
        )
    }

    /// The member of the document that a name with dots means.
    fn member(&self, body: &Value, name: &str) -> Option<(Vec<String>, Value)> {
        let mut path = Vec::new();
        let mut schema = body.clone();
        for part in name.split('.') {
            let mut members = self.schemas.members(&schema).into_iter();
            let known = members.find(|member| plain(&member.name) == plain(part));
            let (name, inner) = match known {
                Some(member) => (member.name, member.schema),
                None if self.schemas.is_open(&schema) => (part.to_owned(), Value::Null),
                None => return None,
            };
            path.push(name);
            schema = inner;
        }
        Some((path, schema))
    }

    fn unknown(&self, name: &str) -> Failure {
        let operation = kebab(&self.operation.name);
        let failure = Failure::usage(format!("`{operation}` takes no --{name}."));
        let flags = flags(self.operation, self.schemas);
        let near = closest(name, flags.iter().map(String::as_str));
        let failure = match near.first() {
            Some(near) => failure.next(format!("Did you mean --{near}?")),
            None => failure,
        };
        failure.next(format!(
            "`pinler api {operation} --help` shows what it takes."
        ))
    }

    fn finish(mut self) -> Outcome<Input> {
        self.place_alone()?;
        if !self.members.is_empty() {
            self.input.body = Some(Value::Object(std::mem::take(&mut self.members)));
        }
        let missing = self.missing();
        if missing.is_empty() {
            return Ok(self.input);
        }
        let operation = kebab(&self.operation.name);
        let missing: Vec<String> = missing.iter().map(|name| format!("--{name}")).collect();
        let what = format!("`{operation}` needs {}.", missing.join(", "));
        Err(Failure::usage(what).next(format!(
            "`pinler api {operation} --help` explains each value and shows an example."
        )))
    }

    /// Gives the words without a flag to the values of the path, in their order. The project may be left out.
    fn place_alone(&mut self) -> Outcome {
        let is_in_project = self.operation.is_in_project();
        let in_path = self.operation.fields.iter();
        let in_path = in_path.filter(|field| field.place == Place::Path);
        let mut open: Vec<&str> = in_path
            .map(|field| field.name.as_str())
            .filter(|name| !self.input.path.contains_key(*name))
            .collect();
        let is_project_open = is_in_project && open.first() == Some(&"id");
        let is_project_named = self.input.project.is_some() || self.alone.len() < open.len();
        if is_project_open && is_project_named {
            open.remove(0);
        }
        if self.alone.len() > open.len() {
            let extra = &self.alone[open.len()];
            let operation = kebab(&self.operation.name);
            return Err(
                Failure::usage(format!("`{operation}` has no place for `{extra}`."))
                    .next("Values are given with their name: --name value.")
                    .next(format!(
                        "`pinler api {operation} --help` shows what it takes."
                    )),
            );
        }
        let placed: Vec<String> = open.into_iter().map(str::to_owned).collect();
        let values = self.alone.drain(..);
        self.input.path.extend(placed.into_iter().zip(values));
        Ok(())
    }

    /// The flags that are needed and were not given. The project is looked for later.
    fn missing(&self) -> Vec<String> {
        let is_given = |place: Place, name: &str| match place {
            Place::Path => {
                let is_project = name == "id" && self.operation.is_in_project();
                is_project || self.input.path.contains_key(name)
            }
            Place::Query => self.input.query.iter().any(|(known, _)| known == name),
            Place::Header => self.input.headers.iter().any(|(known, _)| known == name),
        };
        let fields = self.operation.fields.iter();
        let fields = fields.filter(|field| field.required && !is_given(field.place, &field.name));
        let mut missing: Vec<String> = fields.map(|field| kebab(&field.name)).collect();
        let Some(body) = &self.operation.body else {
            return missing;
        };
        if self.operation.needs_body || self.input.body.is_some() {
            let members = self.schemas.members(body).into_iter();
            let has = |name: &str| {
                let body = self.input.body.as_ref();
                body.is_some_and(|body| body.get(name).is_some())
            };
            let members = members.filter(|member| member.required && !has(&member.name));
            missing.extend(members.map(|member| kebab(&member.name)));
        }
        missing
    }
}

impl Target {
    const fn schema(&self) -> &Value {
        match self {
            Self::Place(_, _, schema) | Self::Member(_, schema) => schema,
        }
    }
}

impl Schemas {
    /// The value a text means for this schema. The error completes the sentence "--flag must be ...".
    fn value(&self, schema: &Value, text: &str) -> Result<Value, String> {
        if text == "null" && self.takes_null(schema) {
            return Ok(Value::Null);
        }
        let choices = self.choices(schema);
        let wrong = || self.words(schema);
        match self.kind(schema) {
            Kind::Text if choices.is_empty() => Ok(Value::from(text)),
            Kind::Text => {
                let mut choices = choices.into_iter();
                let chosen = choices.find(|one| one.eq_ignore_ascii_case(text));
                chosen.map(Value::from).ok_or_else(wrong)
            }
            Kind::Whole => text.parse::<i64>().map(Value::from).map_err(|_| wrong()),
            Kind::Number => match serde_json::from_str(text) {
                Ok(Value::Number(number)) => Ok(Value::Number(number)),
                _ => Err(wrong()),
            },
            Kind::Switch => switch(text).map(Value::from).ok_or_else(wrong),
            Kind::List => self.list(schema, text),
            Kind::Object => match serde_json::from_str(text) {
                Ok(Value::Object(members)) => Ok(Value::Object(members)),
                _ => Err(wrong()),
            },
            Kind::Any => Ok(guessed(text)),
        }
    }

    /// One entry of a list, or the whole list as JSON.
    fn list(&self, schema: &Value, text: &str) -> Result<Value, String> {
        if let Ok(Value::Array(entries)) = serde_json::from_str(text) {
            return Ok(Value::Array(entries));
        }
        let entry = match self.entries(schema) {
            Some(entries) => self.value(entries, text)?,
            None => guessed(text),
        };
        Ok(Value::Array(vec![entry]))
    }
}

/// Every flag an operation takes.
pub(crate) fn flags(operation: &Operation, schemas: &Schemas) -> Vec<String> {
    let mut flags: Vec<String> = Vec::new();
    if operation.is_in_project() {
        flags.push(PROJECT.to_owned());
    }
    flags.extend(operation.fields.iter().map(|field| kebab(&field.name)));
    let members = operation.body.iter().flat_map(|body| schemas.members(body));
    for member in members {
        let flag = kebab(&member.name);
        let inner = schemas.members(&member.schema).into_iter();
        let inner: Vec<String> = inner
            .map(|inner| format!("{flag}.{}", kebab(&inner.name)))
            .collect();
        flags.push(flag);
        flags.extend(inner);
    }
    flags
}

/// `maxPages` and `Idempotency-Key` as flags: `max-pages`, `idempotency-key`.
pub(crate) fn kebab(name: &str) -> String {
    let mut flag = String::new();
    let mut was_small = false;
    for letter in name.chars() {
        if letter.is_ascii_uppercase() && was_small {
            flag.push('-');
        }
        was_small = letter.is_ascii_lowercase() || letter.is_ascii_digit();
        let letter = if letter == '_' { '-' } else { letter };
        flag.push(letter.to_ascii_lowercase());
    }
    flag
}

fn merge(into: &mut Map<String, Value>, from: Map<String, Value>) {
    for (name, value) in from {
        match (into.get_mut(&name), value) {
            (Some(Value::Object(inner)), Value::Object(more)) => merge(inner, more),
            (_, value) => {
                into.insert(name, value);
            }
        }
    }
}

fn needed<'b>(
    name: &str,
    value: Option<String>,
    rest: &mut impl Iterator<Item = &'b str>,
) -> Outcome<String> {
    value
        .or_else(|| rest.next().map(str::to_owned))
        .ok_or_else(|| Failure::usage(format!("--{name} needs a value.")))
}

fn pair(flag: &str, text: &str) -> Outcome<(String, String)> {
    let pair = text.split_once('=');
    pair.map(|(name, value)| (name.to_owned(), value.to_owned()))
        .ok_or_else(|| Failure::usage(format!("--{flag} is written --{flag} name=value.")))
}

fn wrong(operation: &Operation, flag: &str, reason: &str) -> Failure {
    let operation = kebab(&operation.name);
    Failure::usage(format!("--{flag} must be {reason}.")).next(format!(
        "`pinler api {operation} --help` explains each value."
    ))
}

fn switch(text: &str) -> Option<bool> {
    match text.to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" => Some(true),
        "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn is_switch_word(text: &str) -> bool {
    switch(text).is_some()
}

/// A value whose kind the document does not say: JSON when it is JSON, else a text.
fn guessed(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| Value::from(text))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::operation::tests::old;
    use super::*;
    use crate::base::failure::Kind as FailureKind;

    fn typed(name: &str, words: &[&str]) -> Outcome<Input> {
        let document = old();
        let operation = document.named(name).expect(name);
        let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
        read(operation, &document.schemas, &words)
    }

    #[test]
    fn flags_become_the_document_with_their_kinds() {
        let input = typed(
            "startRun",
            &[
                "--provider-id",
                "page-audit",
                "--capability=audit",
                "--input.url",
                "https://example.com",
                "--input.maxPages",
                "5",
                "--project",
                "example.com",
            ],
        )
        .expect("read");
        assert_eq!(input.project.as_deref(), Some("example.com"));
        assert_eq!(
            input.body,
            Some(json!({
                "providerId": "page-audit",
                "capability": "audit",
                "input": { "url": "https://example.com", "maxPages": 5 },
            }))
        );
    }

    #[test]
    fn words_without_a_flag_fill_the_path() {
        let both = typed("getRun", &["p1", "r1"]).expect("read");
        assert_eq!(both.path["id"], "p1");
        assert_eq!(both.path["runId"], "r1");
        let one = typed("getRun", &["r1"]).expect("read");
        assert!(!one.path.contains_key("id"), "the project comes later");
        assert_eq!(one.path["runId"], "r1");
        let named = typed("getRun", &["--project", "p1", "r1"]).expect("read");
        assert_eq!(named.path["runId"], "r1");
        let extra = typed("getRun", &["p1", "r1", "x"]).expect_err("too many");
        assert!(extra.message.contains("`x`"));
    }

    #[test]
    fn a_missing_value_is_named() {
        let failure = typed("startRun", &["--capability", "audit"]).expect_err("incomplete");
        assert_eq!(failure.kind, FailureKind::Usage);
        assert!(failure.message.contains("--provider-id"), "{failure:?}");
        let failure = typed("getRun", &[]).expect_err("incomplete");
        assert_eq!(failure.message, "`get-run` needs --run-id.");
    }

    #[test]
    fn an_unknown_flag_gets_a_suggestion() {
        let failure = typed("listRuns", &["--limt", "5"]).expect_err("unknown");
        assert_eq!(failure.next[0], "Did you mean --limit?");
        let failure = typed("listRuns", &["--limit", "many"]).expect_err("no number");
        assert!(failure.message.starts_with("--limit must be whole number"));
    }

    #[test]
    fn every_page_is_a_wish_of_lists_only() {
        assert!(typed("listRuns", &["--all"]).expect("read").all);
        assert!(typed("getRun", &["--all", "r1"]).is_err());
    }

    #[test]
    fn a_document_from_a_file_gives_way_to_flags() {
        let folder = tempfile::tempdir().expect("a folder");
        let path = folder.path().join("run.json");
        let written = json!({ "providerId": "a", "capability": "audit", "input": { "url": "x", "maxPages": 1 } });
        std::fs::write(&path, written.to_string()).expect("written");
        let path = path.display().to_string();
        let input = typed("startRun", &["--input.url", "y", "--document", &path]).expect("read");
        let body = input.body.expect("a document");
        assert_eq!(body["input"], json!({ "url": "y", "maxPages": 1 }));
    }

    /// Flags with a meaning of their own, whatever the operation takes.
    const OWN: [&str; 10] = [
        "all",
        "document",
        "dry-run",
        "field",
        "from-file",
        "json",
        "jsonl",
        "quiet",
        "table",
        "yes",
    ];

    #[test]
    fn no_operation_takes_a_flag_that_has_a_meaning_of_its_own() {
        let document = old();
        for operation in &document.operations {
            for flag in flags(operation, &document.schemas) {
                assert!(!OWN.contains(&flag.as_str()), "{} {flag}", operation.name);
            }
        }
    }

    #[test]
    fn a_flag_is_the_name_in_small_letters_with_dashes() {
        assert_eq!(kebab("maxPages"), "max-pages");
        assert_eq!(kebab("Idempotency-Key"), "idempotency-key");
        assert_eq!(kebab("only_with_jobs"), "only-with-jobs");
        assert_eq!(kebab("listProjects"), "list-projects");
    }
}
