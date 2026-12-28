// SPDX-License-Identifier: Apache-2.0
//! `pinler api`: any operation of the server, by its name or its address.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use ureq::http::Method;
use url::Url;
use url::form_urlencoded::byte_serialize;

use clap::CommandFactory as _;

use super::cost::{self, Cost};
use crate::args::{Api, Cli};
use crate::base::answer::{Answer, Body, not_pinler, not_signed_in};
use crate::base::client::{Client, REQUEST_KEY, Request};
use crate::base::failure::{Failure, Kind, Outcome};
use crate::base::screen::{Block, Format, Report};
use crate::base::table::Table;
use crate::base::view;
use crate::document::fields::{self, Input, kebab};
use crate::document::operation::{Callers, Document, Operation, Place};
use crate::document::{care, help, kept};
use crate::session::{Session, entries};

/// The entries asked for at a time when every page is wanted, unless the operation allows fewer.
const PAGE: u64 = 200;

/// Runs `pinler api`.
pub(crate) fn run(session: &Session, wanted: &Api) -> Outcome {
    let Some((operation, rest)) = wanted.words.split_first() else {
        return session.screen().out(&usage());
    };
    if matches!(operation.as_str(), "--help" | "-h" | "help") {
        return session.screen().out(&usage());
    }
    let wanted = Wanted {
        operation: operation.clone(),
        rest: rest.to_vec(),
    };
    answer(session, &wanted)
}

/// Runs an operation by its name with what was typed for it.
pub(crate) fn by_name(session: &Session, operation: &str, words: &[String]) -> Outcome {
    let wanted = Wanted {
        operation: operation.to_owned(),
        rest: words.to_vec(),
    };
    answer(session, &wanted)
}

/// The operations of the server with what they do. Empty when the document cannot be had.
pub(crate) fn summaries(session: &Session) -> Vec<(String, String)> {
    let client = session.client().ok();
    let document =
        client.and_then(|client| kept::document(client, &session.places.cache, false).ok());
    let operations = document
        .into_iter()
        .flat_map(|document| document.operations);
    operations.map(|one| (one.name, one.summary)).collect()
}

fn answer(session: &Session, wanted: &Wanted) -> Outcome {
    let client = session.client()?;
    let cache = &session.places.cache;
    let document = kept::document(client, cache, false)?;
    if wanted.operation == "list" {
        return session.show(&list(&document, &wanted.rest));
    }
    if let Ok(found) = find(&document, wanted) {
        return call(session, &document, found);
    }
    // The server may have learned it since the copy was made.
    let document = kept::document(client, cache, true)?;
    let found = find(&document, wanted)?;
    call(session, &document, found)
}

/// The operation that was meant, and what was typed for it.
type Found = (String, Vec<String>);

/// The first word, and the words after it.
struct Wanted {
    operation: String,
    rest: Vec<String>,
}

/// The help of `pinler api` itself.
fn usage() -> String {
    let mut program = Cli::command();
    program.build();
    let api = program.find_subcommand_mut("api");
    api.map_or_default(|api| api.render_long_help().ansi().to_string())
}

fn find(document: &Document, wanted: &Wanted) -> Outcome<Found> {
    let method = wanted.operation.to_uppercase();
    let is_method = matches!(method.as_str(), "GET" | "POST" | "PUT" | "PATCH" | "DELETE");
    if is_method {
        return at_address(document, &method, &wanted.rest);
    }
    let Some(operation) = document.named(&wanted.operation) else {
        let typed = &wanted.operation;
        let what = format!("This server has no operation `{typed}`.");
        let mut failure = Failure::new(Kind::Missing, what);
        let near: Vec<String> = document.close_to(typed).into_iter().map(kebab).collect();
        if !near.is_empty() {
            failure = failure.next(format!("Did you mean {}?", near.join(", ")));
        }
        return Err(failure.next("`pinler api list WORD` searches them."));
    };
    Ok((operation.name.clone(), wanted.rest.clone()))
}

/// The operation at an address. The values in the address become flags.
fn at_address(document: &Document, method: &str, rest: &[String]) -> Outcome<Found> {
    let Some((address, rest)) = rest.split_first().filter(|(one, _)| !one.starts_with('-')) else {
        return Err(Failure::usage("A method needs a path behind it.")
            .next(format!("Such as `pinler api {method} /v1/projects`.")));
    };
    let (path, query) = address.split_once('?').unwrap_or((address, ""));
    let path = format!("/{}", path.trim_matches('/'));
    let method_known: Method = method.parse().unwrap_or_default();
    let Some(operation) = document.at(&method_known, &path) else {
        let what = format!("This server has no {method} {path}.");
        return Err(Failure::new(Kind::Missing, what)
            .next("`pinler api list` shows every operation with its path."));
    };
    let mut words = Vec::new();
    for (name, value) in operation.path.split('/').zip(path.split('/')) {
        if let Some(name) = name
            .strip_prefix('{')
            .and_then(|name| name.strip_suffix('}'))
        {
            words.push(format!("--field={name}={value}"));
        }
    }
    for (name, value) in url::form_urlencoded::parse(query.as_bytes()) {
        words.push(format!("--field={name}={value}"));
    }
    words.extend(rest.iter().cloned());
    Ok((operation.name.clone(), words))
}

fn list(document: &Document, words: &[String]) -> Report {
    let found = document.search(words);
    let mut table = Table::new(&["Operation", "Request", "What it does"]);
    let mut listed = Vec::new();
    for one in &found {
        let request = format!("{} {}", one.method, one.path);
        table.row([kebab(&one.name), request, one.summary.clone()]);
        listed.push(json!({
            "name": one.name,
            "method": one.method.as_str(),
            "path": one.path,
            "summary": one.summary,
            "area": one.area,
            "reads": one.reads(),
            "keys": one.callers != Callers::Other,
        }));
    }
    let mut report = Report::list(listed);
    report.ids = found.iter().map(|one| kebab(&one.name)).collect();
    if table.is_empty() {
        return report.line("No operation has all of these words.");
    }
    let count = found.len();
    report
        .block(Block::Table(table))
        .block(Block::Gap)
        .line(format!(
            "{count} operations. `pinler api OPERATION --help` explains one."
        ))
}

fn call(session: &Session, document: &Document, (name, words): Found) -> Outcome {
    let operation = document.named(&name).ok_or_else(|| {
        Failure::new(
            Kind::Missing,
            format!("This server has no operation `{name}`."),
        )
    })?;
    if words.iter().any(|word| word == "--help" || word == "-h") {
        return session.show(&help::report(operation, &document.schemas));
    }
    let input = fields::read(operation, &document.schemas, &words)?;
    let client = session.client()?;
    if !input.dry_run {
        may_call(operation, client)?;
    }
    let (is_dry, wants_all) = (input.dry_run, input.all);
    let request = request(session, operation, input)?;
    if is_dry {
        return session.show(&shown(client, &request));
    }
    if let Some(reason) = reason(session, client, operation, &request) {
        session.confirm(&format!("{} {reason}", sentence(operation)))?;
    }
    if wants_all {
        return every_page(session, client, operation, &request);
    }
    let answer = client.send(&request)?;
    let is_file = is_file(&answer);
    match answer.body {
        Body::Json(document) if is_file => session.screen().out(&file_text(&document)),
        Body::Json(document) => session.show(&report(document)),
        Body::Text(text) if answer.status == 200 && !text.is_empty() => session.screen().out(&text),
        Body::Broken => Err(not_pinler(answer.status)),
        Body::Text(_) | Body::Empty => {
            let status = answer.status;
            session.show(&Report::of(json!({ "done": true, "status": status })).line("Done."))
        }
    }
}

/// Why a command asks first: what it costs where the server can say, else what is known of every such operation.
/// Whoever agreed with `--yes` is not asked, so nothing is read for it.
fn reason(
    session: &Session,
    client: &Client,
    operation: &Operation,
    request: &Request,
) -> Option<String> {
    if session.globals.yes {
        return None;
    }
    match cost::of(client, operation, request) {
        Cost::Said(sentences) => Some(sentences),
        Cost::Nothing => None,
        Cost::Unknown => care::reason(operation).map(str::to_owned),
    }
}

/// Whether the server sent a file to keep, such as the result of a run. It is written as it came, to be redirected.
fn is_file(answer: &Answer) -> bool {
    let disposition = answer.header("content-disposition").unwrap_or_default();
    disposition.trim_start().starts_with("attachment")
}

/// A JSON file as text, laid out as the server lays it out.
fn file_text(document: &Value) -> String {
    serde_json::to_string_pretty(document).unwrap_or_default()
}

fn sentence(operation: &Operation) -> String {
    let summary = operation.summary.trim_end_matches('.');
    if summary.is_empty() {
        return format!("`{}`.", kebab(&operation.name));
    }
    format!("{summary}.")
}

/// The answer in every form.
pub(crate) fn report(document: Value) -> Report {
    let listed = entries(&document);
    let mut report = if listed.is_empty() && !document.is_array() {
        Report::of(document.clone())
    } else {
        Report::list(listed.to_vec())
    };
    if report.ids.is_empty()
        && let Some(id) = document.get("id").and_then(Value::as_str)
    {
        report.ids = vec![id.to_owned()];
    }
    report.blocks = view::blocks(&document);
    report.data = document;
    report
}

/// Says before the request what the server would refuse.
fn may_call(operation: &Operation, client: &Client) -> Outcome {
    let name = kebab(&operation.name);
    match operation.callers {
        Callers::Other => Err(Failure::new(
            Kind::Refused,
            format!("`{name}` is not for keys: it needs a person signed in with a browser, or a shared link."),
        )
        .next("Do this in the web app.")),
        Callers::Key if !client.has_key() => Err(not_signed_in()),
        Callers::Key | Callers::Anyone => Ok(()),
    }
}

/// The request for what was typed.
fn request(session: &Session, operation: &Operation, input: Input) -> Outcome<Request> {
    let mut values = input.path;
    if operation.is_in_project() {
        let given = values.remove("id").or(input.project);
        let id = match given {
            Some(id) if is_id(&id) => id,
            given if input.dry_run && given.is_none() => "{id}".to_owned(),
            given => session.project(given.as_deref())?.id,
        };
        values.insert("id".to_owned(), id);
    }
    let mut request = Request::new(operation.method.clone(), filled(&operation.path, &values));
    request.query = input.query;
    request.headers = input.headers;
    request.body = input.body;
    if request.body.is_none() && operation.needs_body {
        request.body = Some(json!({}));
    }
    let takes_key = operation.field(Place::Header, REQUEST_KEY).is_some();
    let has_key = request
        .headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case(REQUEST_KEY));
    if takes_key && !has_key {
        request = request.header(REQUEST_KEY, request_key()?);
    }
    Ok(request)
}

/// Whether a text has the form of an id: 36 hexadecimal digits and dashes.
fn is_id(text: &str) -> bool {
    let is_digit = |letter: char| letter.is_ascii_hexdigit() || letter == '-';
    text.len() == 36 && text.chars().all(is_digit)
}

fn filled(path: &str, values: &BTreeMap<String, String>) -> String {
    let mut filled = path.to_owned();
    for (name, value) in values {
        let value: String = if value.starts_with('{') {
            value.clone()
        } else {
            byte_serialize(value.as_bytes()).collect()
        };
        // In a path a space is not a plus.
        filled = filled.replace(&format!("{{{name}}}"), &value.replace('+', "%20"));
    }
    filled
}

/// A new key that lets the server recognise a request that is sent twice.
pub(crate) fn request_key() -> Outcome<String> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|_| Failure::local("This computer gave no random number."))?;
    let digits = bytes.iter().map(|byte| format!("{byte:02x}"));
    Ok(format!("cli-{}", digits.collect::<String>()))
}

/// The request in words, without the key.
fn shown(client: &Client, request: &Request) -> Report {
    let address: Url = client.address(&request.path, &request.query);
    let address = address.as_str().replace("%7Bid%7D", "{id}");
    let headers: BTreeMap<&str, &str> = request
        .headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let mut report = Report::of(json!({
        "method": request.method.as_str(),
        "url": address,
        "headers": headers,
        "body": request.body,
    }))
    .line(format!("{} {address}", request.method));
    for (name, value) in &request.headers {
        report = report.line(format!("{name}: {value}"));
    }
    if let Some(body) = &request.body {
        let body = serde_json::to_string_pretty(body).unwrap_or_default();
        report = report.block(Block::Gap).block(Block::Text(body));
    }
    report.block(Block::Gap).line("Nothing was sent.")
}

/// Reads page after page. With `--jsonl` each page is written when it comes.
fn every_page(
    session: &Session,
    client: &Client,
    operation: &Operation,
    request: &Request,
) -> Outcome {
    let typed = |name: &str| {
        let found = request.query.iter().find(|(known, _)| known == name);
        found.and_then(|(_, value)| value.parse::<u64>().ok())
    };
    let most = operation
        .field(Place::Query, "limit")
        .and_then(|field| field.schema.get("maximum")?.as_u64());
    let limit = typed("limit").unwrap_or_else(|| most.unwrap_or(PAGE).min(PAGE));
    let mut offset = typed("offset").unwrap_or_default();
    let screen = session.screen();
    let mut all: Vec<Value> = Vec::new();
    loop {
        let mut page = request.clone();
        page.query
            .retain(|(name, _)| name != "limit" && name != "offset");
        let page = page
            .query("limit", limit.to_string())
            .query("offset", offset.to_string());
        let answer = client.document(&page)?;
        let found = entries(&answer).to_vec();
        let count = found.len() as u64;
        offset += count;
        if screen.format == Format::Lines {
            screen.stream(&found)?;
        } else {
            all.extend(found);
            screen.progress(&format!("{} read", all.len()));
        }
        let says_more = answer.get("hasMore").and_then(Value::as_bool);
        let has_more = says_more.unwrap_or(count >= limit);
        if count == 0 || !has_more {
            break;
        }
    }
    screen.progress_ends();
    if screen.format == Format::Lines {
        return Ok(());
    }
    let block = view::list(&all);
    session.show(&Report::list(all).block(block))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::operation::tests::old;

    fn wanted(words: &[&str]) -> Wanted {
        let mut words = words.iter().map(|word| (*word).to_owned());
        Wanted {
            operation: words.next().unwrap_or_default(),
            rest: words.collect(),
        }
    }

    #[test]
    fn an_address_becomes_its_operation_with_its_values() {
        let document = old();
        let (name, words) = find(
            &document,
            &wanted(&["get", "v1/projects/p1/runs?limit=5", "--offset", "10"]),
        )
        .expect("found");
        assert_eq!(name, "listRuns");
        assert_eq!(
            words,
            ["--field=id=p1", "--field=limit=5", "--offset", "10"]
        );
        let operation = document.named(&name).expect("there");
        let input = fields::read(operation, &document.schemas, &words).expect("read");
        assert_eq!(input.path["id"], "p1");
        assert_eq!(input.query.len(), 2);
    }

    #[test]
    fn what_does_not_exist_is_missing() {
        let document = old();
        for words in [
            &["get-runs-please"][..],
            &["GET", "/v1/nothing"],
            &["listProject"],
        ] {
            let failure = find(&document, &wanted(words)).expect_err("not there");
            assert_eq!(failure.kind, Kind::Missing);
        }
        let failure = find(&document, &wanted(&["listProject"])).expect_err("not there");
        assert!(failure.next[0].contains("list-projects"));
        let failure = find(&document, &wanted(&["GET"])).expect_err("no path");
        assert_eq!(failure.kind, Kind::Usage);
    }

    #[test]
    fn a_value_in_a_path_cannot_leave_its_place() {
        let values = BTreeMap::from([("slug".to_owned(), "a/../b c".to_owned())]);
        assert_eq!(
            filled("/v1/content/{slug}", &values),
            "/v1/content/a%2F..%2Fb%20c"
        );
    }

    #[test]
    fn an_id_is_told_from_a_name() {
        assert!(is_id("3f1c2a9e-5b7d-4c1e-9a64-2d8f0b6e7c15"));
        assert!(!is_id("example.com"));
    }
}
