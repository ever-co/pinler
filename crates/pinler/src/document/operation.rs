// SPDX-License-Identifier: Apache-2.0
//! The operations of the document, and how a person names one.

use serde_json::Value;
use ureq::http::Method;

use super::schema::Schemas;

/// The path of the operations that work inside one project. The id in it may come from the chosen project.
const PROJECT_PATH: &str = "/v1/projects/{id}";
/// The credential a key is.
const KEY_SCHEME: &str = "tenantBearer";
/// The mark of the new server that says what a tool made from the operation may do.
const TOOL: &str = "x-pinler-tool";
/// The rules of the new server for an operation.
const POLICY: &str = "x-pinler-policy";
const METHODS: [&str; 5] = ["get", "post", "put", "patch", "delete"];

/// Where a value of a request goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// Into the path.
    Path,
    /// Into the query.
    Query,
    /// Into a header.
    Header,
}

/// One value an operation takes beside its document.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Field {
    /// Its name in the document.
    pub(crate) name: String,
    /// Where it goes.
    pub(crate) place: Place,
    /// Whether the operation needs it.
    pub(crate) required: bool,
    /// What it is.
    pub(crate) about: String,
    /// Its schema.
    pub(crate) schema: Value,
}

/// Who may call an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Callers {
    /// Everybody, without a key too.
    Anyone,
    /// Somebody with a key.
    Key,
    /// A person signed in with a browser, or the holder of a shared link. A key is refused.
    Other,
}

/// One operation.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Operation {
    /// Its name, such as `listProjects`.
    pub(crate) name: String,
    /// Its method.
    pub(crate) method: Method,
    /// Its path, with the names of its values in braces.
    pub(crate) path: String,
    /// What it does, in a line.
    pub(crate) summary: String,
    /// More about it.
    pub(crate) about: String,
    /// The area it belongs to.
    pub(crate) area: String,
    /// The values of its path, its query and its headers.
    pub(crate) fields: Vec<Field>,
    /// The schema of the document it takes.
    pub(crate) body: Option<Value>,
    /// Whether it needs that document.
    pub(crate) needs_body: bool,
    /// Who may call it.
    pub(crate) callers: Callers,
    /// The access an integration key needs, when the server says it.
    pub(crate) key_scope: Option<String>,
    /// The name of the agent tool made from it.
    pub(crate) tool: Option<String>,
    /// Whether the server marks it as one that takes something away.
    pub(crate) is_destructive: bool,
    /// The answers it gives: a status and what it means.
    pub(crate) answers: Vec<(String, String)>,
}

impl Operation {
    /// Whether it only reads.
    pub(crate) fn reads(&self) -> bool {
        self.method == Method::GET
    }

    /// Whether its first value is the id of a project.
    pub(crate) fn is_in_project(&self) -> bool {
        self.path
            .strip_prefix(PROJECT_PATH)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }

    /// A value by its place and name.
    pub(crate) fn field(&self, place: Place, name: &str) -> Option<&Field> {
        let mut fields = self.fields.iter();
        fields.find(|field| field.place == place && field.name.eq_ignore_ascii_case(name))
    }

    /// Whether its answer comes in parts that `limit` and `offset` choose.
    pub(crate) fn has_pages(&self) -> bool {
        let has = |name| self.field(Place::Query, name).is_some();
        has("limit") && has("offset")
    }

    /// Whether `path` is an address of this operation.
    fn is_at(&self, path: &str) -> bool {
        let wanted: Vec<&str> = self.path.split('/').collect();
        let given: Vec<&str> = path.split('/').collect();
        let same = |(wanted, given): (&&str, &&str)| wanted == given || wanted.starts_with('{');
        wanted.len() == given.len() && wanted.iter().zip(&given).all(same)
    }
}

/// The API document.
#[derive(Debug, Clone)]
pub(crate) struct Document {
    /// Every operation, in the order of the document.
    pub(crate) operations: Vec<Operation>,
    /// The schemas its operations share.
    pub(crate) schemas: Schemas,
}

impl Document {
    /// Reads the document of a server. None: this is no API document.
    pub(crate) fn read(document: &Value) -> Option<Self> {
        let paths = document.get("paths")?.as_object()?;
        let schemas = Schemas::of(document);
        let mut operations = Vec::new();
        for (path, item) in paths {
            let shared = item.get("parameters");
            for method in METHODS {
                if let Some(declared) = item.get(method) {
                    operations.extend(operation(path, method, declared, shared, &schemas));
                }
            }
        }
        Some(Self {
            operations,
            schemas,
        })
    }

    /// The operation a person means by this name: as the document writes it, with dashes, with underscores, or the name
    /// of its agent tool.
    pub(crate) fn named(&self, typed: &str) -> Option<&Operation> {
        let wanted = plain(typed);
        let by_name = self
            .operations
            .iter()
            .find(|one| plain(&one.name) == wanted);
        by_name.or_else(|| {
            self.operations.iter().find(|one| {
                let tool = one.tool.as_deref();
                tool.is_some_and(|tool| plain(tool) == wanted)
            })
        })
    }

    /// The operation at an address. Where two fit, the one that writes more of the path out is meant.
    pub(crate) fn at(&self, method: &Method, path: &str) -> Option<&Operation> {
        let there = self
            .operations
            .iter()
            .filter(|one| one.method == *method && one.is_at(path));
        there.min_by_key(|one| one.path.matches('{').count())
    }

    /// The operations in which every word appears.
    pub(crate) fn search(&self, words: &[String]) -> Vec<&Operation> {
        let words: Vec<String> = words.iter().map(|word| word.to_lowercase()).collect();
        let matches = |one: &&Operation| {
            let tool = one.tool.as_deref().unwrap_or_default();
            let parts = [
                one.name.as_str(),
                &one.path,
                &one.summary,
                &one.area,
                one.method.as_str(),
                tool,
            ];
            let text = parts.join(" ").to_lowercase();
            words.iter().all(|word| text.contains(word))
        };
        self.operations.iter().filter(matches).collect()
    }

    /// Up to three names close to one that does not exist.
    pub(crate) fn close_to(&self, typed: &str) -> Vec<&str> {
        let names = self.operations.iter().map(|one| one.name.as_str());
        closest(typed, names)
    }
}

/// A name in small letters without what separates its words.
pub(crate) fn plain(name: &str) -> String {
    name.chars()
        .filter(|letter| !matches!(letter, '-' | '_' | ' '))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Up to three of these names that differ little from what was typed, the closest first.
pub(crate) fn closest<'a>(typed: &str, names: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let wanted = plain(typed);
    let farthest = wanted.chars().count() / 3 + 1;
    let mut near: Vec<(usize, &str)> = names
        .map(|name| (distance(&wanted, &plain(name)), name))
        .filter(|(steps, _)| *steps <= farthest)
        .collect();
    near.sort_unstable();
    near.into_iter().take(3).map(|(_, name)| name).collect()
}

/// How many letters have to change to get from one word to the other.
fn distance(from: &str, to: &str) -> usize {
    let to: Vec<char> = to.chars().collect();
    let mut above: Vec<usize> = (0..=to.len()).collect();
    for (row, letter) in from.chars().enumerate() {
        let mut line = vec![row + 1];
        for (column, other) in to.iter().enumerate() {
            let replaced = above[column] + usize::from(letter != *other);
            let added = line[column] + 1;
            let removed = above[column + 1] + 1;
            line.push(replaced.min(added).min(removed));
        }
        above = line;
    }
    above.last().copied().unwrap_or_default()
}

fn operation(
    path: &str,
    method: &str,
    declared: &Value,
    shared: Option<&Value>,
    schemas: &Schemas,
) -> Option<Operation> {
    let at = |pointer: &str| declared.pointer(pointer).and_then(Value::as_str);
    let text = |pointer: &str| at(pointer).unwrap_or_default().trim().to_owned();
    let body = declared.get("requestBody");
    let body = body.map(|body| schemas.resolved(body));
    let takes = body.and_then(|body| body.pointer("/content/application~1json/schema"));
    let needs_body = body.and_then(|body| body.get("required")?.as_bool());
    let tool = declared.get(TOOL);
    let takes_away = tool.and_then(|tool| tool.pointer("/hints/destructive")?.as_bool());
    let key_scope = declared
        .get(POLICY)
        .and_then(|policy| policy.pointer("/access/integration_access")?.as_str());
    let tool = tool.and_then(|tool| tool.get("name")?.as_str());
    Some(Operation {
        name: at("/operationId")?.to_owned(),
        method: method.to_uppercase().parse().ok()?,
        path: path.to_owned(),
        summary: text("/summary"),
        about: text("/description"),
        area: text("/tags/0"),
        fields: fields(path, declared.get("parameters"), shared, schemas),
        body: takes.cloned(),
        needs_body: needs_body.unwrap_or_default(),
        callers: callers(declared.get("security")),
        key_scope: key_scope.map(str::to_owned),
        tool: tool.map(str::to_owned),
        is_destructive: takes_away.unwrap_or_default(),
        answers: answers(declared, schemas),
    })
}

/// The values of an operation, those in its path first, in the order of the path.
fn fields(
    path: &str,
    own: Option<&Value>,
    shared: Option<&Value>,
    schemas: &Schemas,
) -> Vec<Field> {
    let listed = [shared, own].into_iter().flatten();
    let listed = listed.filter_map(Value::as_array).flatten();
    let mut fields: Vec<Field> = Vec::new();
    for field in listed.filter_map(|one| field(schemas.resolved(one))) {
        fields.retain(|known| known.place != field.place || known.name != field.name);
        fields.push(field);
    }
    let in_path = |field: &Field| path.find(&format!("{{{}}}", field.name));
    fields.sort_by_key(|field| (field.place != Place::Path, in_path(field)));
    fields
}

fn field(declared: &Value) -> Option<Field> {
    let place = match declared.get("in")?.as_str()? {
        "path" => Place::Path,
        "query" => Place::Query,
        "header" => Place::Header,
        _ => return None,
    };
    let required = declared.get("required").and_then(Value::as_bool);
    let about = declared.get("description").and_then(Value::as_str);
    Some(Field {
        name: declared.get("name")?.as_str()?.to_owned(),
        place,
        required: place == Place::Path || required.unwrap_or_default(),
        about: about.unwrap_or_default().to_owned(),
        schema: declared.get("schema").cloned().unwrap_or_default(),
    })
}

/// Without a rule of its own an operation has the rule of the document, which asks for a key.
fn callers(security: Option<&Value>) -> Callers {
    let Some(ways) = security.and_then(Value::as_array) else {
        return Callers::Key;
    };
    let is_open = |way: &Value| way.as_object().is_some_and(serde_json::Map::is_empty);
    if ways.is_empty() || ways.iter().any(is_open) {
        return Callers::Anyone;
    }
    if ways.iter().any(|way| way.get(KEY_SCHEME).is_some()) {
        return Callers::Key;
    }
    Callers::Other
}

fn answers(declared: &Value, schemas: &Schemas) -> Vec<(String, String)> {
    let listed = declared.get("responses").and_then(Value::as_object);
    let answers = listed.into_iter().flatten().map(|(status, answer)| {
        let about = schemas.resolved(answer).get("description");
        let about = about.and_then(Value::as_str).unwrap_or_default();
        (status.clone(), about.to_owned())
    });
    answers.collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The document of the old server, as the repository keeps it.
    pub(crate) fn old() -> Document {
        read(include_str!("../../../../contracts/openapi/old.json"))
    }

    pub(crate) fn new() -> Document {
        read(include_str!(
            "../../../../contracts/openapi/pinler-api.v1.json"
        ))
    }

    fn read(text: &str) -> Document {
        let document = serde_json::from_str(text).expect("the document");
        Document::read(&document).expect("operations")
    }

    #[test]
    fn every_operation_of_the_old_document_is_read() {
        let text = include_str!("../../../../contracts/openapi/old.json");
        let written = text.matches("\"operationId\"").count();
        assert_eq!(old().operations.len(), written);
        assert!(written > 250);
    }

    #[test]
    fn an_operation_answers_to_every_way_of_writing_its_name() {
        let document = old();
        for typed in [
            "listProjects",
            "list-projects",
            "list_projects",
            "LISTPROJECTS",
        ] {
            let found = document.named(typed).expect(typed);
            assert_eq!(found.path, "/v1/projects");
        }
        assert!(document.named("list").is_none());
        assert_eq!(document.close_to("listProject")[0], "listProjects");
    }

    #[test]
    fn the_name_of_the_agent_tool_is_a_name_too() {
        let document = new();
        let found = document.named("who_am_i").expect("by its tool");
        assert_eq!(found.name, "getMe");
        assert_eq!(found.key_scope.as_deref(), Some("read"));
    }

    #[test]
    fn an_address_finds_its_operation() {
        let document = old();
        let run = document.at(&Method::GET, "/v1/projects/1/runs/2");
        assert_eq!(run.map(|one| one.name.as_str()), Some("getRun"));
        let summary = document.at(&Method::GET, "/v1/projects/1/submissions/summary");
        assert_eq!(
            summary.map(|one| one.name.as_str()),
            Some("getSubmissionSummary")
        );
        assert!(document.at(&Method::PUT, "/v1/projects/1/runs/2").is_none());
    }

    #[test]
    fn values_come_from_the_path_and_the_operation_in_order() {
        let document = old();
        let compare = document.named("compareRuns").expect("there");
        let names: Vec<&str> = compare
            .fields
            .iter()
            .map(|field| field.name.as_str())
            .collect();
        assert_eq!(names, ["id", "runId", "baselineId"]);
        assert!(compare.is_in_project());
        let projects = document.named("listProjects").expect("there");
        assert!(!projects.is_in_project());
        assert!(projects.has_pages());
    }

    #[test]
    fn who_may_call_is_read_from_the_security_of_the_operation() {
        let document = old();
        let callers = |name: &str| document.named(name).expect(name).callers;
        assert_eq!(callers("health"), Callers::Anyone);
        assert_eq!(callers("checkCanonical"), Callers::Anyone);
        assert_eq!(callers("listProjects"), Callers::Key);
        assert_eq!(callers("listWorkspaces"), Callers::Other);
    }
}
