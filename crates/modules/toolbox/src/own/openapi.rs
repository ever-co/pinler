// SPDX-License-Identifier: Apache-2.0
//! A draft of the files of a service from its OpenAPI document. Nothing is fetched and nothing is kept: the workspace reads
//! the draft, changes what it wants and writes it like any files of its own.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_catalog_api::{Catalog, Provider, Tool};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use time::Date;

use super::read;

/// The longest document read.
pub(crate) const LONGEST: usize = 2 * 1024 * 1024;
/// The most operations taken from one document.
const MOST_TOOLS: usize = 200;
const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];
/// How deep a schema is followed.
const DEEPEST: usize = 3;
/// How many references in a row are followed.
const MOST_HOPS: usize = 5;
const FORMATS: [&str; 5] = ["email", "uri", "date", "date-time", "hostname"];
const KINDS: [&str; 6] = ["object", "array", "string", "number", "integer", "boolean"];
/// What a schema keeps beside its type, its members and its list.
const KEPT: [&str; 11] = [
    "title",
    "description",
    "default",
    "minimum",
    "maximum",
    "minLength",
    "maxLength",
    "minItems",
    "maxItems",
    "pattern",
    "examples",
];
const LONGEST_TEXT: usize = 500;

/// What the draft is made for.
pub(crate) struct Asked<'a> {
    /// The id of the service.
    pub(crate) service: &'a str,
    /// Where the calls go, when the document does not say it.
    pub(crate) origin: Option<&'a str>,
    /// The areas of the service.
    pub(crate) areas: &'a [String],
    /// The day the files are written.
    pub(crate) today: Date,
}

/// The files, and a sentence for each part of the document that was left out.
#[derive(Debug, Default)]
pub(crate) struct Draft {
    pub(crate) files: BTreeMap<String, String>,
    pub(crate) left: Vec<String>,
}

/// One operation of the document.
struct Operation<'a> {
    path: &'a str,
    method: &'a str,
    shared: &'a [Value],
    value: &'a Value,
}

/// How the key of the service is sent, so that no input sends it again.
#[derive(Default)]
struct KeyPlace {
    header: Option<String>,
    query: Option<String>,
}

/// The inputs of a tool and where each goes.
#[derive(Default)]
struct Inputs {
    properties: Map<String, Value>,
    required: Vec<String>,
}

impl Inputs {
    /// Adds an input under a name a template can hold, and gives that name back.
    fn add(&mut self, given: &str, field: Value, required: bool) -> String {
        let base = safe_name(given);
        let mut name = base.clone();
        let mut number = 2;
        while self.properties.contains_key(&name) {
            name = format!("{base}{number}");
            number += 1;
        }
        self.properties.insert(name.clone(), field);
        if required {
            self.required.push(name.clone());
        }
        name
    }

    fn schema(self) -> Value {
        let mut schema = json!({ "type": "object", "properties": self.properties });
        if !self.required.is_empty() {
            schema["required"] = json!(self.required);
        }
        schema
    }
}

/// The files of a service from the text of its OpenAPI document, in JSON or YAML.
pub(crate) fn draft(catalog: &Catalog, asked: &Asked<'_>, text: &str) -> Result<Draft, String> {
    if text.len() > LONGEST {
        return Err("The document is larger than 2 MB.".to_owned());
    }
    let neither = |_| "The document is neither JSON nor YAML.".to_owned();
    let document: Value = serde_saphyr::from_str(text).map_err(neither)?;
    let version = document.get("openapi").and_then(Value::as_str);
    if !version.is_some_and(|version| version.starts_with("3.")) {
        return Err("Give an OpenAPI 3 document.".to_owned());
    }
    let no_origin =
        || "Give the address the calls go to, such as https://api.example.com/v1.".to_owned();
    let origin = origin_of(&document, asked.origin).ok_or_else(no_origin)?;
    let mut draft = Draft::default();
    let (provider, key) = provider_of(&document, asked, &origin, &mut draft.left);
    let provider_file = format!("providers/{}/provider.yaml", asked.service);
    draft
        .files
        .insert(provider_file.clone(), yaml::<Provider>(provider)?);
    let source = text_at(&document, "/externalDocs/url").unwrap_or(origin);
    let mut slugs = BTreeSet::new();
    for operation in operations(&document, &mut draft.left) {
        let slug = slug_of(&operation, &mut slugs);
        let tool = tool_of(
            &document,
            asked,
            &slug,
            &operation,
            &key,
            &source,
            &mut draft.left,
        );
        let file = format!("providers/{}/tools/{slug}.yaml", asked.service);
        match yaml::<Tool>(tool) {
            Ok(text) => drop(draft.files.insert(file, text)),
            Err(problem) => draft.left.push(format!("{slug}: {problem}")),
        }
    }
    leave_out_what_fails(catalog, asked.service, &provider_file, &mut draft)?;
    Ok(draft)
}

/// Takes away each tool whose file the checks refuse, and refuses the draft when its service is refused.
fn leave_out_what_fails(
    catalog: &Catalog,
    service: &str,
    provider_file: &str,
    draft: &mut Draft,
) -> Result<(), String> {
    for _ in 0..3 {
        let Err(problems) = read(catalog, service, &draft.files) else {
            return Ok(());
        };
        for problem in problems {
            if problem.file == provider_file {
                let field = problem.field.unwrap_or_default();
                return Err(format!(
                    "The service could not be described: {field} {}.",
                    problem.message
                ));
            }
            if draft.files.remove(&problem.file).is_some() {
                let name = problem
                    .file
                    .rsplit('/')
                    .next()
                    .unwrap_or_default()
                    .trim_end_matches(".yaml");
                draft.left.push(format!("{name}: {}", problem.message));
            }
        }
    }
    Ok(())
}

/// A value read as one kind of file, written as YAML.
fn yaml<T: DeserializeOwned + Serialize>(value: Value) -> Result<String, String> {
    let typed: T = serde_json::from_value(value).map_err(|error| error.to_string())?;
    serde_saphyr::to_string(&typed).map_err(|error| error.to_string())
}

fn origin_of(document: &Value, given: Option<&str>) -> Option<String> {
    let first = document.pointer("/servers/0/url").and_then(Value::as_str);
    let origin = given.or(first)?.trim_end_matches('/');
    let read = url::Url::parse(origin).ok()?;
    let fits = read.scheme() == "https" && read.host_str().is_some() && !origin.contains('{');
    fits.then(|| origin.to_owned())
}

fn provider_of(
    document: &Value,
    asked: &Asked<'_>,
    origin: &str,
    left: &mut Vec<String>,
) -> (Value, KeyPlace) {
    let title = text_at(document, "/info/title").unwrap_or_else(|| asked.service.to_owned());
    let about = text_at(document, "/info/description")
        .and_then(|text| first_sentence(&text))
        .unwrap_or_else(|| format!("The tools of {title}, described by the workspace."));
    let home = url::Url::parse(origin).map_or_else(
        |_| origin.to_owned(),
        |read| read.origin().ascii_serialization(),
    );
    let docs = text_at(document, "/externalDocs/url").unwrap_or_else(|| home.clone());
    let (access, key) = access_of(document, left);
    let today = day(asked.today);
    let provider = json!({
        "kind": "provider",
        "version": 1,
        "id": asked.service,
        "title": cut(&title, 80),
        "about": about,
        "home": home,
        "docs": docs,
        "areas": asked.areas,
        "origin": origin,
        "access": access,
        "terms": { "resale": "ownKeyOnly", "source": docs, "checked": today, "note": "The workspace calls the service with its own key." },
        "checked": today,
    });
    (provider, key)
}

/// The way in of the first scheme the document asks for, or of the first it names.
fn access_of(document: &Value, left: &mut Vec<String>) -> (Value, KeyPlace) {
    let schemes = document
        .pointer("/components/securitySchemes")
        .and_then(Value::as_object);
    let asked = document
        .pointer("/security/0")
        .and_then(Value::as_object)
        .and_then(|first| first.keys().next());
    let chosen = asked.or_else(|| schemes.and_then(|all| all.keys().next()));
    let scheme = chosen.and_then(|name| schemes.and_then(|all| all.get(name)));
    let Some(scheme) = scheme else {
        return (json!({ "way": "none" }), KeyPlace::default());
    };
    let kind = scheme
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let place = scheme.get("in").and_then(Value::as_str).unwrap_or_default();
    let name = scheme
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let http = scheme
        .get("scheme")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_ascii_lowercase();
    let key = json!([{ "id": "key", "label": "API key", "secret": true }]);
    match (kind, place, http.as_str()) {
        ("apiKey", "header", _) if !name.is_empty() => {
            let access =
                json!({ "way": "key", "fields": key, "send": { "header": name, "as": "${key}" } });
            (
                access,
                KeyPlace {
                    header: Some(name),
                    query: None,
                },
            )
        }
        ("apiKey", "query", _) if !name.is_empty() => {
            let access =
                json!({ "way": "key", "fields": key, "send": { "query": name, "as": "${key}" } });
            (
                access,
                KeyPlace {
                    header: None,
                    query: Some(name),
                },
            )
        }
        ("http", _, "basic") => {
            let fields = json!([
                { "id": "login", "label": "User name", "secret": false },
                { "id": "password", "label": "Password", "secret": true }
            ]);
            let send = json!({ "user": "${login}", "password": "${password}" });
            let access = json!({ "way": "basic", "fields": fields, "send": send });
            (
                access,
                KeyPlace {
                    header: Some("Authorization".to_owned()),
                    query: None,
                },
            )
        }
        _ => {
            if kind != "http" {
                left.push(format!(
                    "The sign-in {kind} is not imported; the service takes a token as its key."
                ));
            }
            let token = json!([{ "id": "key", "label": "Access token", "secret": true }]);
            let send = json!({ "header": "Authorization", "as": "Bearer ${key}" });
            let access = json!({ "way": "key", "fields": token, "send": send });
            (
                access,
                KeyPlace {
                    header: Some("Authorization".to_owned()),
                    query: None,
                },
            )
        }
    }
}

fn operations<'a>(document: &'a Value, left: &mut Vec<String>) -> Vec<Operation<'a>> {
    let mut found = Vec::new();
    let paths = document.get("paths").and_then(Value::as_object);
    for (path, item) in paths.into_iter().flatten() {
        let shared = item
            .get("parameters")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        for method in METHODS {
            let Some(value) = item.get(method) else {
                continue;
            };
            found.push(Operation {
                path,
                method,
                shared,
                value,
            });
        }
    }
    if found.len() > MOST_TOOLS {
        left.push(format!(
            "Only the first {MOST_TOOLS} of {} operations were taken.",
            found.len()
        ));
        found.truncate(MOST_TOOLS);
    }
    found
}

/// A file name for the operation: its id in small words with hyphens, or its method and path.
fn slug_of(operation: &Operation<'_>, taken: &mut BTreeSet<String>) -> String {
    let id = operation.value.get("operationId").and_then(Value::as_str);
    let given = id.map_or_else(
        || format!("{} {}", operation.method, operation.path),
        str::to_owned,
    );
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut previous_small = false;
    for one in given.chars() {
        if !one.is_ascii_alphanumeric() {
            words.push(std::mem::take(&mut word));
            previous_small = false;
            continue;
        }
        if one.is_ascii_uppercase() && previous_small {
            words.push(std::mem::take(&mut word));
        }
        previous_small = one.is_ascii_lowercase() || one.is_ascii_digit();
        word.push(one.to_ascii_lowercase());
    }
    words.push(word);
    words.retain(|word| !word.is_empty());
    let base = cut(&words.join("-"), 60).trim_end_matches('-').to_owned();
    let base = if base.is_empty() {
        operation.method.to_owned()
    } else {
        base
    };
    let mut slug = base.clone();
    let mut number = 2;
    while !taken.insert(slug.clone()) {
        slug = format!("{base}-{number}");
        number += 1;
    }
    slug
}

fn tool_of(
    document: &Value,
    asked: &Asked<'_>,
    slug: &str,
    operation: &Operation<'_>,
    key: &KeyPlace,
    source: &str,
    left: &mut Vec<String>,
) -> Value {
    let value = operation.value;
    let summary = value.get("summary").and_then(Value::as_str);
    let fallback = format!(
        "{} {}",
        operation.method.to_ascii_uppercase(),
        operation.path
    );
    let title = cut(summary.unwrap_or(&fallback), 80);
    let description = value
        .get("description")
        .and_then(Value::as_str)
        .and_then(first_sentence);
    let about = description.unwrap_or_else(|| title.clone());
    let mut inputs = Inputs::default();
    let mut request = json!({ "method": operation.method.to_ascii_uppercase() });
    let path = parameters_into(
        document,
        slug,
        operation,
        key,
        &mut inputs,
        &mut request,
        left,
    );
    request["path"] = json!(path);
    body_into(document, slug, value, &mut inputs, &mut request, left);
    let effect = if operation.method == "get" {
        "read"
    } else {
        "write"
    };
    let today = day(asked.today);
    let mut tool = json!({
        "kind": "tool",
        "version": 1,
        "id": format!("{}.{slug}", asked.service),
        "title": title,
        "about": about,
        "effect": effect,
        "input": inputs.schema(),
        "request": request,
        "answer": { "form": answer_form(document, value) },
        "price": { "per": "plan", "source": source, "checked": today, "note": "Part of the workspace's own plan with the service." },
        "checked": today,
    });
    if let Some(docs) = text_at(value, "/externalDocs/url") {
        tool["docs"] = json!(docs);
    }
    tool
}

/// Puts the parameters of the operation into the inputs and the request, and gives back the path with its inputs.
fn parameters_into(
    document: &Value,
    slug: &str,
    operation: &Operation<'_>,
    key: &KeyPlace,
    inputs: &mut Inputs,
    request: &mut Value,
    left: &mut Vec<String>,
) -> String {
    let own = operation
        .value
        .get("parameters")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let mut by_place: BTreeMap<(String, String), &Value> = BTreeMap::new();
    let mut order = Vec::new();
    for parameter in operation.shared.iter().chain(own) {
        let parameter = resolved(document, parameter);
        let place = parameter
            .get("in")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let name = parameter
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let at = (place, name);
        if by_place.insert(at.clone(), parameter).is_none() {
            order.push(at);
        }
    }
    let mut path = operation.path.to_owned();
    let mut query = Map::new();
    let mut headers = Map::new();
    for at in order {
        let (place, name) = &at;
        let Some(parameter) = by_place.get(&at) else {
            continue;
        };
        let is_key_header = key
            .header
            .as_deref()
            .is_some_and(|key| key.eq_ignore_ascii_case(name));
        let is_key_query = key.query.as_deref() == Some(name.as_str());
        if name.is_empty() || is_key_header || is_key_query {
            continue;
        }
        let required = place == "path"
            || parameter
                .get("required")
                .and_then(Value::as_bool)
                .unwrap_or(false);
        let mut field = parameter.get("schema").map_or_else(
            || json!({ "type": "string" }),
            |schema| field_of(document, schema, 0),
        );
        let description = parameter.get("description").and_then(Value::as_str);
        if let (Some(text), Some(field)) = (description, field.as_object_mut()) {
            field
                .entry("description")
                .or_insert_with(|| json!(cut(text, LONGEST_TEXT)));
        }
        match place.as_str() {
            "path" => {
                let input = inputs.add(name, field, required);
                path = path.replace(&format!("{{{name}}}"), &format!("${{input.{input}}}"));
            }
            "query" => {
                let input = inputs.add(name, field, required);
                query.insert(name.clone(), json!(format!("${{input.{input}}}")));
            }
            "header" => {
                let input = inputs.add(name, field, required);
                headers.insert(name.clone(), json!(format!("${{input.{input}}}")));
            }
            _ => left.push(format!("{slug}: the {place} value {name} is not sent.")),
        }
    }
    if !query.is_empty() {
        request["query"] = Value::Object(query);
    }
    if !headers.is_empty() {
        request["headers"] = Value::Object(headers);
    }
    path
}

/// Each member of a JSON or form body becomes an input.
fn body_into(
    document: &Value,
    slug: &str,
    operation: &Value,
    inputs: &mut Inputs,
    request: &mut Value,
    left: &mut Vec<String>,
) {
    let Some(body) = operation
        .get("requestBody")
        .map(|body| resolved(document, body))
    else {
        return;
    };
    let Some(content) = body.get("content").and_then(Value::as_object) else {
        return;
    };
    let json_kind = content.keys().find(|kind| kind.contains("json"));
    let form_kind = content
        .keys()
        .find(|kind| kind.as_str() == "application/x-www-form-urlencoded");
    let (kind, place) = match (json_kind, form_kind) {
        (Some(kind), _) => (kind, "body"),
        (None, Some(kind)) => (kind, "form"),
        _ => {
            left.push(format!("{slug}: only JSON and form bodies are taken."));
            return;
        }
    };
    let schema = content
        .get(kind)
        .and_then(|kind| kind.get("schema"))
        .map(|schema| resolved(document, schema));
    let members = schema
        .and_then(|schema| schema.get("properties"))
        .and_then(Value::as_object);
    let Some(members) = members else {
        left.push(format!(
            "{slug}: a body that is not an object with members is not taken."
        ));
        return;
    };
    let needed: Vec<&str> = schema
        .and_then(|schema| schema.get("required"))
        .and_then(Value::as_array)
        .map_or_default(|names| names.iter().filter_map(Value::as_str).collect());
    let body_needed = body
        .get("required")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut sent = Map::new();
    for (name, member) in members {
        let required = body_needed && needed.contains(&name.as_str());
        let input = inputs.add(name, field_of(document, member, 0), required);
        sent.insert(name.clone(), json!(format!("${{input.{input}}}")));
    }
    request[place] = Value::Object(sent);
}

/// A schema cut down to what the files of the catalog hold.
fn field_of(document: &Value, schema: &Value, depth: usize) -> Value {
    let schema = merged(document, schema);
    let types = schema.get("type");
    let named = types.and_then(Value::as_str).or_else(|| {
        let listed = types.and_then(Value::as_array).into_iter().flatten();
        listed
            .filter_map(Value::as_str)
            .find(|kind| *kind != "null")
    });
    let has_members = schema.get("properties").is_some();
    let kind = named
        .filter(|kind| KINDS.contains(kind))
        .unwrap_or(if has_members { "object" } else { "string" });
    let mut field = Map::new();
    field.insert("type".to_owned(), json!(kind));
    for name in KEPT {
        if let Some(value) = schema.get(name) {
            field.insert(name.to_owned(), value.clone());
        }
    }
    for name in ["title", "description"] {
        if let Some(text) = field.get(name).and_then(Value::as_str) {
            let short = cut(text, LONGEST_TEXT);
            field.insert(name.to_owned(), json!(short));
        }
    }
    if field
        .get("examples")
        .is_some_and(|examples| !examples.is_array())
    {
        field.remove("examples");
    }
    if let Some(choices) = schema.get("enum").and_then(Value::as_array) {
        let plain: Vec<&Value> = choices.iter().filter(|choice| !choice.is_null()).collect();
        field.insert("enum".to_owned(), json!(plain));
    }
    let format = schema
        .get("format")
        .and_then(Value::as_str)
        .filter(|format| FORMATS.contains(format));
    if let (Some(format), "string") = (format, kind) {
        field.insert("format".to_owned(), json!(format));
    }
    if kind == "object" && depth < DEEPEST {
        members_into(document, &schema, depth, &mut field);
    }
    if kind == "array" {
        let items = schema.get("items").filter(|_| depth < DEEPEST);
        let items = items.map_or_else(
            || json!({ "type": "string" }),
            |items| field_of(document, items, depth + 1),
        );
        field.insert("items".to_owned(), items);
    }
    Value::Object(field)
}

fn members_into(document: &Value, schema: &Value, depth: usize, field: &mut Map<String, Value>) {
    let Some(members) = schema.get("properties").and_then(Value::as_object) else {
        return;
    };
    let mut kept = Map::new();
    for (name, member) in members {
        kept.insert(name.clone(), field_of(document, member, depth + 1));
    }
    let needed = schema
        .get("required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let needed: Vec<&Value> = needed
        .filter(|name| name.as_str().is_some_and(|name| kept.contains_key(name)))
        .collect();
    field.insert("properties".to_owned(), Value::Object(kept));
    if !needed.is_empty() {
        field.insert("required".to_owned(), json!(needed));
    }
}

/// A schema with its reference followed, its `allOf` joined and the first choice of a `oneOf` or `anyOf` taken.
fn merged(document: &Value, schema: &Value) -> Value {
    let schema = resolved(document, schema);
    if let Some(parts) = schema.get("allOf").and_then(Value::as_array) {
        let mut joined = Map::new();
        let mut members = Map::new();
        let mut needed = Vec::new();
        for part in parts.iter().map(|part| resolved(document, part)) {
            if let Some(part) = part.as_object() {
                for (name, value) in part {
                    joined.entry(name.clone()).or_insert_with(|| value.clone());
                }
            }
            if let Some(more) = part.get("properties").and_then(Value::as_object) {
                members.extend(more.clone());
            }
            if let Some(more) = part.get("required").and_then(Value::as_array) {
                needed.extend(more.iter().cloned());
            }
        }
        joined.insert("properties".to_owned(), Value::Object(members));
        joined.insert("required".to_owned(), Value::Array(needed));
        return Value::Object(joined);
    }
    let first = ["oneOf", "anyOf"]
        .iter()
        .find_map(|name| schema.get(*name).and_then(|choices| choices.get(0)));
    first.map_or_else(|| schema.clone(), |first| resolved(document, first).clone())
}

/// A value with its local `$ref` followed, a few times at most.
fn resolved<'a>(document: &'a Value, value: &'a Value) -> &'a Value {
    let mut current = value;
    for _ in 0..MOST_HOPS {
        let Some(reference) = current.get("$ref").and_then(Value::as_str) else {
            return current;
        };
        let Some(target) = reference
            .strip_prefix('#')
            .and_then(|pointer| document.pointer(pointer))
        else {
            return current;
        };
        current = target;
    }
    current
}

/// `text` for an answer that is only text, else `json`.
fn answer_form(document: &Value, operation: &Value) -> &'static str {
    let responses = operation.get("responses").and_then(Value::as_object);
    let success = responses
        .into_iter()
        .flatten()
        .find(|(status, _)| status.starts_with('2'));
    let content = success
        .map(|(_, answer)| resolved(document, answer))
        .and_then(|answer| answer.get("content"));
    let kinds: Vec<&String> = content
        .and_then(Value::as_object)
        .map_or_default(|content| content.keys().collect());
    let only_text = !kinds.is_empty() && kinds.iter().all(|kind| kind.starts_with("text/"));
    if only_text { "text" } else { "json" }
}

/// A name a template can hold: letters and digits, the words after the first starting with a capital.
fn safe_name(given: &str) -> String {
    let mut name = String::new();
    let mut capital = false;
    for one in given.chars() {
        if !one.is_ascii_alphanumeric() {
            capital = !name.is_empty();
            continue;
        }
        name.push(if capital {
            one.to_ascii_uppercase()
        } else {
            one
        });
        capital = false;
    }
    if name
        .chars()
        .next()
        .is_none_or(|first| first.is_ascii_digit())
    {
        name.insert(0, '_');
    }
    name
}

fn text_at(value: &Value, pointer: &str) -> Option<String> {
    let text = value.pointer(pointer).and_then(Value::as_str)?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// The first sentence of a text, on one line.
fn first_sentence(text: &str) -> Option<String> {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let end = line.find(". ").map_or(line.len(), |end| end + 1);
    let sentence = cut(&line[..end], 300);
    (!sentence.is_empty()).then_some(sentence)
}

fn cut(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

fn day(date: Date) -> String {
    let (year, month, number) = (date.year(), u8::from(date.month()), date.day());
    format!("{year:04}-{month:02}-{number:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_become_names_a_template_holds() {
        assert_eq!(safe_name("page[size]"), "pageSize");
        assert_eq!(safe_name("X-Request-Id"), "XRequestId");
        assert_eq!(safe_name("2fa"), "_2fa");
        let operation = Operation {
            path: "/v1/people/{id}",
            method: "get",
            shared: &[],
            value: &Value::Null,
        };
        let mut taken = BTreeSet::new();
        assert_eq!(slug_of(&operation, &mut taken), "get-v1-people-id");
        assert_eq!(slug_of(&operation, &mut taken), "get-v1-people-id-2");
        let named = json!({ "operationId": "listHTTPRoutes_v2" });
        let operation = Operation {
            value: &named,
            ..operation
        };
        assert_eq!(slug_of(&operation, &mut taken), "list-httproutes-v2");
    }

    #[test]
    fn a_schema_keeps_what_a_form_shows() {
        let document = json!({ "components": { "schemas": { "Size": { "type": ["integer", "null"], "minimum": 1, "nullable": true } } } });
        let schema = json!({
            "allOf": [
                { "properties": { "size": { "$ref": "#/components/schemas/Size" } }, "required": ["size"] },
                { "properties": { "tags": { "type": "array", "items": { "type": "string", "format": "uuid" } } } }
            ]
        });
        let field = field_of(&document, &schema, 0);
        let expected = json!({
            "type": "object",
            "properties": {
                "size": { "type": "integer", "minimum": 1 },
                "tags": { "type": "array", "items": { "type": "string" } }
            },
            "required": ["size"]
        });
        assert_eq!(field, expected);
    }
}
