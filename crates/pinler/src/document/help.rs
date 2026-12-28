// SPDX-License-Identifier: Apache-2.0
//! The help of an operation, made from the document.

use serde_json::{Value, json};

use super::care;
use super::example;
use super::fields::{PROJECT, kebab};
use super::operation::{Callers, Operation, Place};
use super::schema::{Kind, Schemas};
use crate::base::screen::{Block, Report};
use crate::base::table::Table;

/// One value as the help shows it.
struct Line {
    flag: String,
    name: String,
    place: &'static str,
    required: bool,
    kind: String,
    about: String,
}

/// Everything about one operation.
pub(crate) fn report(operation: &Operation, schemas: &Schemas) -> Report {
    let name = kebab(&operation.name);
    let lines = lines(operation, schemas);
    let example = example::command(operation, schemas);
    let mut report = Report::of(document(operation, &lines, &example)).id(&operation.name);
    if !operation.summary.is_empty() {
        report = report.line(&operation.summary);
    }
    if !operation.about.is_empty() && operation.about != operation.summary {
        report = report.line(&operation.about);
    }
    report = report
        .line(format!("{} {}", operation.method, operation.path))
        .heading("Usage")
        .line(format!("pinler api {name} [--name value ...]"));
    if !lines.is_empty() {
        report = report.heading("Values").block(Block::Table(table(&lines)));
    }
    report = report
        .heading("Also")
        .block(Block::Table(also(operation)))
        .heading("Example")
        .line(example)
        .heading("Who may call it")
        .line(callers(operation));
    if let Some(reason) = care::reason(operation) {
        report = report
            .heading("Before it happens")
            .line(format!("{reason} You are asked first; `--yes` agrees."));
    }
    report
}

fn table(lines: &[Line]) -> Table {
    let mut table = Table::new(&["Value", "Needed", "Kind", "What it is"]);
    for line in lines {
        let needed = if line.required { "yes" } else { "" };
        table.row([
            format!("--{}", line.flag),
            needed.to_owned(),
            line.kind.clone(),
            line.about.clone(),
        ]);
    }
    table
}

fn also(operation: &Operation) -> Table {
    let mut table = Table::new(&["Flag", "What it does"]);
    let mut row = |flag: &str, about: &str| table.row([flag.to_owned(), about.to_owned()]);
    if operation.body.is_some() {
        row(
            "--document FILE",
            "reads the values from a JSON file; `-` is the standard input",
        );
        row(
            "--from-file name=FILE",
            "takes the text of one value from a file",
        );
    }
    if operation.has_pages() {
        row("--all", "reads every page");
    }
    row(
        "--field name=value",
        "gives a value whose name is also a flag of the program",
    );
    row("--dry-run", "shows the request and sends nothing");
    table
}

fn lines(operation: &Operation, schemas: &Schemas) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    for field in &operation.fields {
        let is_project = field.name == "id" && operation.is_in_project();
        let place = match field.place {
            Place::Path => "path",
            Place::Query => "query",
            Place::Header => "header",
        };
        lines.push(if is_project {
            Line {
                flag: PROJECT.to_owned(),
                name: field.name.clone(),
                place,
                required: false,
                kind: "name, site or id".to_owned(),
                about: "The project. Without it: the one you chose with `pinler projects use`."
                    .to_owned(),
            }
        } else {
            Line {
                flag: kebab(&field.name),
                name: field.name.clone(),
                place,
                required: field.required,
                kind: schemas.words(&field.schema),
                about: field.about.clone(),
            }
        });
    }
    let body = operation.body.iter();
    for member in body.flat_map(|body| schemas.members(body)) {
        let flag = kebab(&member.name);
        lines.push(member_line(
            &flag,
            &member.name,
            member.required,
            &member.schema,
            schemas,
        ));
        if schemas.kind(&member.schema) != Kind::Object {
            continue;
        }
        for inner in schemas.members(&member.schema) {
            let flag = format!("{flag}.{}", kebab(&inner.name));
            let name = format!("{}.{}", member.name, inner.name);
            let required = member.required && inner.required;
            lines.push(member_line(&flag, &name, required, &inner.schema, schemas));
        }
    }
    lines
}

fn member_line(flag: &str, name: &str, required: bool, schema: &Value, schemas: &Schemas) -> Line {
    let about = [schema, schemas.meant(schema)];
    let mut about = about
        .iter()
        .filter_map(|schema| schema.get("description")?.as_str());
    Line {
        flag: flag.to_owned(),
        name: name.to_owned(),
        place: "document",
        required,
        kind: schemas.words(schema),
        about: about.next().unwrap_or_default().to_owned(),
    }
}

fn callers(operation: &Operation) -> String {
    match (operation.callers, operation.key_scope.as_deref()) {
        (Callers::Anyone, _) => "Everybody, also without signing in.".to_owned(),
        (Callers::Other, _) => {
            "Not a key: a person signed in with a browser, or the holder of a shared link."
                .to_owned()
        }
        (Callers::Key, Some("read")) => "A key with Read access or more.".to_owned(),
        (Callers::Key, Some("research")) => "A key with Research access.".to_owned(),
        (Callers::Key, Some(_)) => "The key of the operator; no integration key.".to_owned(),
        (Callers::Key, None) => "Somebody with a key whose access covers it.".to_owned(),
    }
}

fn document(operation: &Operation, lines: &[Line], example: &str) -> Value {
    let values = lines.iter().map(|line| {
        json!({
            "flag": format!("--{}", line.flag),
            "name": line.name,
            "in": line.place,
            "required": line.required,
            "kind": line.kind,
            "description": line.about,
        })
    });
    let answers = operation.answers.iter();
    let answers = answers.map(|(status, about)| json!({ "status": status, "description": about }));
    json!({
        "name": operation.name,
        "method": operation.method.as_str(),
        "path": operation.path,
        "summary": operation.summary,
        "description": operation.about,
        "callers": callers(operation),
        "asksFirst": care::reason(operation),
        "values": values.collect::<Value>(),
        "answers": answers.collect::<Value>(),
        "example": example,
    })
}

#[cfg(test)]
mod tests {
    use super::super::operation::tests::old;
    use super::*;

    #[test]
    fn the_help_names_every_value_with_its_kind() {
        let document = old();
        let run = document.named("startRun").expect("there");
        let report = report(run, &document.schemas);
        let values = report.data["values"].as_array().expect("values");
        let flags: Vec<&str> = values
            .iter()
            .filter_map(|value| value["flag"].as_str())
            .collect();
        assert!(flags.starts_with(&["--project"]), "{flags:?}");
        assert!(flags.contains(&"--provider-id"));
        assert!(flags.contains(&"--capability"));
        assert!(report.data["asksFirst"].is_string());
    }
}
