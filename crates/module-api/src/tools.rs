// SPDX-License-Identifier: Apache-2.0
//! The agent tools of a module, worked out from its operations and the notes on them.

use std::collections::{BTreeMap, BTreeSet};

use axum::http::Method;
use ever_pinler_core::access::AccessRule;
use ever_pinler_core::name::{ModuleId, ToolName};
use ever_pinler_http::{ModuleRouter, each_operation, policy_of};
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote, ToolPolicy};
use ever_pinler_plugin_api::undo::{Undo, UndoValue};
use serde_json::{Map, Value, json};
use utoipa::openapi::OpenApi;
use utoipa::openapi::path::Operation;

use crate::context::ModuleContext;
use crate::module::Module;

/// Where the document of an API keeps its named schemas, and where a schema on its own keeps them.
const IN_DOCUMENT: &str = "#/components/schemas/";
const IN_SCHEMA: &str = "#/$defs/";

/// Headers the tool server writes itself, which no input of a tool may name: the credential, the cookies, the name of
/// the server, the chosen workspace and the kind of the body.
pub const HEADERS_OF_THE_SERVER: [&str; 5] = [
    "authorization",
    "cookie",
    "host",
    "x-pinler-workspace",
    "content-type",
];

/// A tool an agent can use.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentTool {
    /// Its note: the name, and how the input becomes a request.
    pub note: ToolNote,
    /// The module it belongs to.
    pub module: ModuleId,
    /// The text an agent reads.
    pub description: String,
    /// The marks an agent reads before it uses the tool.
    pub hints: ToolHints,
    /// The JSON schema of its input: one flat object.
    pub input: Value,
    /// Where each input of the flat object goes in the request, by its name.
    pub places: BTreeMap<String, Member>,
    /// Who may use it.
    pub access: AccessRule,
    /// The operation behind it. Absent for a tool that is code alone.
    pub operation: Option<ToolOperation>,
}

/// The operation behind a tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOperation {
    /// Its id in the API document.
    pub id: String,
    /// Its method.
    pub method: Method,
    /// Its path, with the names of its values in braces.
    pub path: String,
    /// Whether it reads a JSON body.
    pub takes_body: bool,
}

impl AgentTool {
    /// Whether a call may change something: the question the guard asks before the operation of the tool runs.
    #[must_use]
    pub fn changes(&self) -> bool {
        match &self.operation {
            Some(operation) => !matches!(operation.method, Method::GET | Method::HEAD),
            None => self.hints.read_only != Some(true),
        }
    }
}

/// The tools of a module, and what is wrong with their notes. The server starts with nothing wrong.
#[must_use]
pub fn tools_of(module: &dyn Module) -> (Vec<AgentTool>, Vec<String>) {
    let (_, document, _) = ModuleRouter::<ModuleContext>::into_parts(module.router());
    let schemas = named_schemas(&document);
    let mut tools = Vec::new();
    let mut answers = BTreeMap::new();
    let mut problems = Vec::new();
    for (method, path, operation) in each_operation(&document) {
        let Some(policy) = policy_of(operation) else {
            continue;
        };
        let ToolPolicy::Tool(note) = policy.tool else {
            continue;
        };
        let mut input = Input::new(&note, &schemas);
        input.parameters(operation);
        let takes_body = input.body(operation);
        let (schema, places, wrong) = input.finish();
        problems.extend(wrong);
        answers.insert(note.name.clone(), members_of_answer(operation, &schemas));
        tools.push(AgentTool {
            module: module.id(),
            description: text_of(&note, operation),
            hints: note.hints.unwrap_or_else(|| hints_of(&method)),
            input: schema,
            places,
            access: policy.access,
            operation: Some(ToolOperation {
                id: operation.operation_id.clone().unwrap_or_default(),
                method,
                path: path.to_owned(),
                takes_body,
            }),
            note: *note,
        });
    }
    let alone = module.tool_handlers().into_iter();
    tools.extend(alone.filter_map(|handler| {
        let tool = handler.alone?;
        Some(AgentTool {
            module: module.id(),
            description: tool.note.description.clone().unwrap_or_default(),
            hints: tool.note.hints.unwrap_or_default(),
            input: tool.input.to_value(),
            places: BTreeMap::new(),
            access: tool.access,
            operation: None,
            note: tool.note,
        })
    }));
    problems.extend(pricers_missing(&tools));
    problems.extend(decisions_unread(&tools));
    problems.extend(undos_missing(&tools, &answers));
    problems.extend(approvals_unasked(&tools));
    (tools, problems)
}

/// The members of what an operation answers when it worked.
fn members_of_answer(operation: &Operation, schemas: &Map<String, Value>) -> BTreeSet<String> {
    let answers = serde_json::to_value(&operation.responses).unwrap_or_default();
    let answers = answers.as_object().into_iter().flatten();
    let worked = answers.filter(|(code, _)| code.starts_with('2'));
    let schemas_of =
        worked.filter_map(|(_, answer)| answer.pointer("/content/application~1json/schema"));
    schemas_of
        .flat_map(|schema| members_of(schema, schemas))
        .collect()
}

/// The members of a value of this schema, with those of every schema it is put together from.
fn members_of(schema: &Value, schemas: &Map<String, Value>) -> BTreeSet<String> {
    let schema = follow(schema, schemas);
    let own = schema.get("properties").and_then(Value::as_object);
    let own = own.into_iter().flatten().map(|(name, _)| name.clone());
    let parts = schema.get("allOf").and_then(Value::as_array);
    let parts = parts.into_iter().flatten();
    let of_parts = parts.flat_map(|part| members_of(part, schemas));
    own.chain(of_parts).collect()
}

/// A tool whose work nobody could take back as its note says: the other tool is not in the module or changes nothing,
/// one of its inputs comes from nowhere, the answer lacks a value it needs, or it could take away another record.
fn undos_missing(
    tools: &[AgentTool],
    answers: &BTreeMap<ToolName, BTreeSet<String>>,
) -> Vec<String> {
    let mut problems = Vec::new();
    for tool in tools {
        let Some(undo) = &tool.note.undone_by else {
            continue;
        };
        let (name, by) = (&tool.note.name, &undo.tool);
        let other = tools.iter().find(|other| other.note.name == *by);
        let Some(other) = other.filter(|other| other.hints.read_only != Some(true)) else {
            problems.push(format!(
                "the tool {name} is undone by {by}, which is no tool of its module that changes something"
            ));
            continue;
        };
        let needed = other.input.get("required").and_then(Value::as_array);
        let needed = needed.into_iter().flatten().filter_map(Value::as_str);
        let nowhere = needed.filter(|input| !undo.with.contains_key(*input) && !takes(tool, input));
        problems.extend(nowhere.map(|input| {
            format!("the tool {name} is undone by {by}, and nothing says what its {input} is")
        }));
        problems.extend(ids_not_of_the_answer(tool, undo, other));
        for (input, value) in &undo.with {
            if !takes(other, input) {
                problems.push(format!(
                    "the tool {name} is undone by {by} with {input}, which that tool does not take"
                ));
            }
            if let UndoValue::Answer(member) = value
                && !answers
                    .get(name)
                    .is_some_and(|members| members.contains(member))
            {
                problems.push(format!(
                    "the tool {name} is undone with {member} of its answer, which does not have it"
                ));
            }
        }
    }
    problems
}

/// The first words of the tools that take nothing away: the record they change stays where it is.
const TAKES_NOTHING_AWAY: [&str; 7] = [
    "pause", "rename", "reopen", "restore", "resume", "set", "update",
];

/// The ids an undo that takes something away would get from the call, not from its answer. The call may have been given
/// another record than the one it made: the undo of a copy would take the original away.
fn ids_not_of_the_answer(tool: &AgentTool, undo: &Undo, other: &AgentTool) -> Vec<String> {
    if !takes_away(undo, other) || has_one_address(tool, other) {
        return Vec::new();
    }
    let (name, by) = (&tool.note.name, &undo.tool);
    let inputs = other.input.get("properties").and_then(Value::as_object);
    let inputs = inputs.into_iter().flatten().map(|(input, _)| input);
    let unsaid = inputs.filter(|input| match undo.with.get(*input) {
        Some(value) => matches!(value, UndoValue::Fixed(_)),
        None => takes(tool, input),
    });
    unsaid
        .filter(|input| is_id(other, input))
        .map(|input| {
            format!(
                "the tool {name} is undone by {by}, which takes something away, and does not say that its {input} comes from the answer: it could take away what the call was given"
            )
        })
        .collect()
}

/// Whether an undo takes a record away: the mark of the other tool says so, its name does not say that the record stays,
/// or the undo turns the record off.
fn takes_away(undo: &Undo, other: &AgentTool) -> bool {
    let name = other.note.name.as_str();
    let first = name.split('_').next().unwrap_or(name);
    let turns_off = undo.with.iter().any(|(input, value)| match value {
        UndoValue::Answer(_) => false,
        UndoValue::Fixed(value) => !matches!(
            (input.as_str(), value.as_bool()),
            ("archived", Some(false)) | ("enabled", Some(true))
        ),
    });
    other.hints.destructive == Some(true) || !TAKES_NOTHING_AWAY.contains(&first) || turns_off
}

/// Whether both have the same address below a record, such as the link of a report that is made and revoked there. Then
/// the ids only say where that is.
fn has_one_address(tool: &AgentTool, other: &AgentTool) -> bool {
    match (&tool.operation, &other.operation) {
        (Some(one), Some(other)) => one.path == other.path && !one.path.ends_with('}'),
        _ => false,
    }
}

/// Whether an input names the record a tool changes. The project does not count: it is the place where the record is. Nor
/// does an id in the body of a change to one record, such as the persona of a prompt: the path names that record.
fn is_id(tool: &AgentTool, input: &str) -> bool {
    let is_in_path = |input: &str| {
        let place = tool.places.get(input);
        input != "projectId" && place.is_some_and(|place| place.as_str().starts_with("path."))
    };
    let method = tool.operation.as_ref().map(|operation| &operation.method);
    let changes_one = matches!(method, Some(&Method::PATCH | &Method::PUT))
        && tool.places.keys().any(|input| is_in_path(input));
    let is_named_so = input.ends_with("Id") || input.ends_with("Ids");
    is_in_path(input) || (is_named_so && input != "projectId" && !changes_one)
}

/// A tool priced by a tool its module does not have, or by one that changes something.
fn pricers_missing(tools: &[AgentTool]) -> Vec<String> {
    let reads = |name: &ToolName| {
        let pricer = tools.iter().find(|tool| tool.note.name == *name);
        pricer.is_some_and(|pricer| pricer.hints.read_only == Some(true))
    };
    let priced = tools
        .iter()
        .filter_map(|tool| Some((&tool.note.name, tool.note.priced_by.as_ref()?)));
    priced
        .filter(|(_, pricer)| !reads(pricer))
        .map(|(tool, pricer)| {
            format!(
                "the tool {tool} is priced by {pricer}, which is no tool of its module that reads"
            )
        })
        .collect()
}

/// A tool that records a yes and does not say that a person decides, so an agent would say it for them.
fn approvals_unasked(tools: &[AgentTool]) -> Vec<String> {
    let unasked =
        |tool: &&AgentTool| tool.access.approves.is_some() && tool.note.decision.is_none();
    let problem = |tool: &AgentTool| {
        let name = &tool.note.name;
        format!("the tool {name} approves something and does not say that a person decides")
    };
    tools.iter().filter(unasked).map(problem).collect()
}

/// A decision or a change a person could not see: its reading tool is not in the module, changes something, needs an
/// input the deciding tool does not take or is kept from the browser, or a value it shows stands nowhere.
fn decisions_unread(tools: &[AgentTool]) -> Vec<String> {
    let mut problems = Vec::new();
    let shown = tools.iter().flat_map(|tool| {
        let notes = [&tool.note.decision, &tool.note.change];
        let notes = notes.into_iter().flatten();
        notes.map(move |decision| (tool, decision))
    });
    for (tool, decision) in shown {
        let name = &tool.note.name;
        if let Some(reader) = &decision.read_by
            && !tools
                .iter()
                .any(|one| one.note.name == *reader && reads_for(one, tool))
        {
            problems.push(format!(
                "the tool {name} shows its decision with {reader}, which is no tool of its module that reads from the same inputs"
            ));
        }
        let nowhere = decision.shows.iter().filter(|shown| match shown.input() {
            Some(path) => !takes(tool, path),
            None => {
                decision.read_by.is_none() || shown.chosen_by().any(|input| !takes(tool, input))
            }
        });
        problems.extend(nowhere.map(|shown| {
            let path = &shown.path;
            format!("the tool {name} shows {path} with its decision, which stands nowhere")
        }));
        let read = decision.shows.iter().any(|shown| shown.input().is_none());
        let chosen = tool.input.get("properties").and_then(Value::as_object);
        let says_what = match &decision.read_by {
            Some(_) => read,
            None => !decision.shows.is_empty() || chosen.is_none_or(Map::is_empty),
        };
        if !says_what {
            problems.push(format!(
                "the tool {name} lets a person decide without showing them what: name a value that says it"
            ));
        }
        if let Some(member) = &decision.version
            && (decision.read_by.is_none() || !takes(tool, member))
        {
            problems.push(format!(
                "the tool {name} compares the version of its decision by {member}, which it does not take or nothing reads"
            ));
        }
    }
    problems
}

/// Whether this tool reads, for everyone who may use the other one, from inputs the other one takes.
fn reads_for(reader: &AgentTool, tool: &AgentTool) -> bool {
    let needed = reader.input.get("required").and_then(Value::as_array);
    let mut needed = needed.into_iter().flatten().filter_map(Value::as_str);
    reader.hints.read_only == Some(true)
        && (reader.access.browser || !tool.access.browser)
        && needed.all(|input| takes(tool, input))
}

/// Whether the input of the tool has the first member of this path.
fn takes(tool: &AgentTool, path: &str) -> bool {
    let name = path.split(['.', '[']).next().unwrap_or(path);
    let properties = tool.input.get("properties");
    properties.is_some_and(|properties| properties.get(name).is_some())
}

fn named_schemas(document: &OpenApi) -> Map<String, Value> {
    let components = document.components.as_ref();
    let schemas = components.map_or_default(|components| components.schemas.iter().collect());
    let schemas: Vec<_> = schemas;
    let as_json = |schema| serde_json::to_value(schema).unwrap_or_default();
    schemas
        .into_iter()
        .map(|(name, schema)| (name.clone(), as_json(schema)))
        .collect()
}

/// The schema a schema stands for: itself, or the one it names.
fn follow<'a>(schema: &'a Value, schemas: &'a Map<String, Value>) -> &'a Value {
    let reference = schema.get("$ref").and_then(Value::as_str);
    let name = reference.and_then(|reference| reference.strip_prefix(IN_DOCUMENT));
    match name.and_then(|name| schemas.get(name)) {
        Some(named) => follow(named, schemas),
        None => schema,
    }
}

/// The text of the note, else what the operation says about itself.
fn text_of(note: &ToolNote, operation: &Operation) -> String {
    if let Some(text) = &note.description {
        return text.clone();
    }
    let texts = [&operation.summary, &operation.description];
    let texts = texts.into_iter().flatten().map(|text| text.trim());
    let texts: Vec<&str> = texts.filter(|text| !text.is_empty()).collect();
    texts.join(" ")
}

const fn hints_of(method: &Method) -> ToolHints {
    match *method {
        Method::GET | Method::HEAD => ToolHints::reads(),
        Method::DELETE => ToolHints::writes().destructive(true),
        _ => ToolHints::writes(),
    }
}

/// Brings the values of a request together under the names an agent gives them.
struct Input<'a> {
    note: &'a ToolNote,
    /// Every named schema of the document.
    schemas: &'a Map<String, Value>,
    members: Map<String, Value>,
    places: BTreeMap<String, Member>,
    required: Vec<String>,
    /// The values of the request that were seen, to find a note about one that does not exist.
    seen: BTreeSet<Member>,
    problems: Vec<String>,
}

impl<'a> Input<'a> {
    fn new(note: &'a ToolNote, schemas: &'a Map<String, Value>) -> Self {
        Self {
            note,
            schemas,
            members: Map::new(),
            places: BTreeMap::new(),
            required: Vec::new(),
            seen: BTreeSet::new(),
            problems: Vec::new(),
        }
    }

    /// The values in the path, in the query and in headers.
    fn parameters(&mut self, operation: &Operation) {
        let parameters = serde_json::to_value(&operation.parameters).unwrap_or_default();
        for parameter in parameters.as_array().into_iter().flatten() {
            let text = |name: &str| parameter.get(name).and_then(Value::as_str);
            let name = text("name").unwrap_or_default();
            let member = match text("in") {
                Some("path") => Member::path(name),
                Some("query") => Member::query(name),
                Some("header") => Member::header(name),
                _ => continue,
            };
            let mut schema = parameter.get("schema").cloned().unwrap_or(json!({}));
            if let (Some(words), Some(schema)) = (text("description"), schema.as_object_mut()) {
                schema.insert("description".to_owned(), words.into());
            }
            let is_required = parameter.get("required") == Some(&Value::Bool(true));
            self.add(&member, name, schema, is_required);
        }
    }

    /// The members of the body. A body that is no object with members is one value with the name `body`. True when the
    /// operation reads a JSON body.
    fn body(&mut self, operation: &Operation) -> bool {
        let body = serde_json::to_value(&operation.request_body).unwrap_or_default();
        let Some(schema) = body.pointer("/content/application~1json/schema") else {
            return false;
        };
        if matches!(self.note.body, Some(ToolBody::None | ToolBody::EmptyObject)) {
            return true;
        }
        let is_needed = body.get("required") != Some(&Value::Bool(false));
        let whole = follow(schema, self.schemas).clone();
        let Some(members) = whole.get("properties").and_then(Value::as_object) else {
            self.add(&Member::body(""), "body", schema.clone(), is_needed);
            return true;
        };
        let required = whole.get("required").and_then(Value::as_array);
        for (name, schema) in members {
            let is_required = required.is_some_and(|required| required.contains(&json!(name)));
            let member = Member::body(name);
            self.add(&member, name, schema.clone(), is_needed && is_required);
        }
        true
    }

    fn add(&mut self, member: &Member, name: &str, mut schema: Value, is_required: bool) {
        self.seen.insert(member.clone());
        let header = member
            .as_str()
            .strip_prefix("header.")
            .map(str::to_ascii_lowercase);
        if header.is_some_and(|header| HEADERS_OF_THE_SERVER.contains(&header.as_str())) {
            return self.complain(member, "is a header the tool server writes itself");
        }
        let map = &self.note.input;
        if map.constant.contains_key(member) {
            return;
        }
        if map.hide.contains(member) {
            if is_required && self.note.handler.is_none() {
                self.complain(member, "is hidden, although the operation needs it");
            }
            return;
        }
        let name = map.rename.get(member).map_or(name, String::as_str);
        let default = map.default.get(name);
        if let (Some(default), Some(schema)) = (default, schema.as_object_mut()) {
            schema.insert("default".to_owned(), default.clone());
        }
        if is_required && default.is_none() {
            self.required.push(name.to_owned());
        }
        self.places.insert(name.to_owned(), member.clone());
        if self.members.insert(name.to_owned(), schema).is_some() {
            self.complain(member, "has the name of another input");
        }
    }

    fn complain(&mut self, member: &Member, what: &str) {
        let (tool, member) = (&self.note.name, member.as_str());
        let problem = format!("the note of {tool} names {member}: it {what}");
        self.problems.push(problem);
    }

    fn finish(mut self) -> (Value, BTreeMap<String, Member>, Vec<String>) {
        let map = &self.note.input;
        let named = map.rename.keys().chain(map.constant.keys());
        let named: Vec<Member> = named.chain(&map.hide).cloned().collect();
        for member in named {
            if !self.seen.contains(&member) {
                self.complain(&member, "is no value of the operation");
            }
        }
        let mut schema = json!({ "type": "object", "properties": self.members });
        if !self.required.is_empty() {
            schema["required"] = json!(self.required);
        }
        let named = standing_alone(&mut schema, self.schemas);
        if !named.is_empty() {
            schema["$defs"] = json!(named);
        }
        (schema, self.places, self.problems)
    }
}

/// Lets a schema point into itself, and gives every named schema it needs for that.
fn standing_alone(schema: &mut Value, all: &Map<String, Value>) -> BTreeMap<String, Value> {
    let mut open = Vec::new();
    point_inside(schema, &mut open);
    let mut named = BTreeMap::new();
    while let Some(name) = open.pop() {
        if named.contains_key(&name) {
            continue;
        }
        let mut schema = all.get(&name).cloned().unwrap_or_default();
        point_inside(&mut schema, &mut open);
        named.insert(name, schema);
    }
    named
}

fn point_inside(schema: &mut Value, names: &mut Vec<String>) {
    match schema {
        Value::Object(members) => {
            let reference = members.get_mut("$ref");
            if let Some(Value::String(reference)) = reference
                && let Some(name) = reference.strip_prefix(IN_DOCUMENT)
            {
                names.push(name.to_owned());
                *reference = format!("{IN_SCHEMA}{name}");
            }
            for member in members.values_mut() {
                point_inside(member, names);
            }
        }
        Value::Array(entries) => {
            for entry in entries {
                point_inside(entry, names);
            }
        }
        _ => {}
    }
}
