// SPDX-License-Identifier: Apache-2.0
//! `pinler tools` and `pinler run`: the toolbox of the server, its tools and jobs, with the price before a run.

use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use ureq::http::Method;

use super::api::request_key;
use super::runs::text;
use crate::args::{RunTool, Tools};
use crate::base::client::{Client, REQUEST_KEY, Request};
use crate::base::failure::{Failure, Kind, Outcome};
use crate::base::files;
use crate::base::screen::{Block, Report};
use crate::base::table::Table;
use crate::base::view;
use crate::document::kept;
use crate::document::operation::{Document, Place};
use crate::session::{Session, entries};

const TOOLS: &str = "/v1/toolbox/tools";
const JOBS: &str = "/v1/toolbox/jobs";
const RUNS: &str = "/v1/toolbox/runs";
const PEOPLE: &str = "/v1/toolbox/people-search";
/// The names a search may give its words under.
const WORDS: [&str; 4] = ["q", "query", "search", "words"];
/// The state of a run of a tool that goes on.
const WORKING: [&str; 3] = ["working", "running", "queued"];
const FAILED: [&str; 3] = ["failed", "error", "cancelled"];
const LONGEST: Duration = Duration::from_mins(30);

/// `pinler tools`.
pub(crate) fn tools(session: &Session, wanted: &Tools) -> Outcome {
    let client = session.client()?;
    let document = toolbox(session, client)?;
    let (path, words) = match wanted {
        Tools::Search { words } => (TOOLS.to_owned(), words.join(" ")),
        Tools::Jobs { words } => (JOBS.to_owned(), words.join(" ")),
        Tools::Show { id } => return show(session, client, id),
        Tools::People { switch, purpose } => {
            return people(session, client, switch.as_deref(), purpose.as_deref());
        }
    };
    let mut request = Request::get(&path);
    if !words.is_empty() {
        let operation = document.at(&Method::GET, &path);
        let takes =
            |name: &&&str| operation.is_some_and(|one| one.field(Place::Query, name).is_some());
        let name = WORDS.iter().find(takes).copied().unwrap_or(WORDS[0]);
        request = request.query(name, words);
    }
    let answer = client.document(&request)?;
    let found = entries(&answer).to_vec();
    let mut table = Table::new(&["Id", "Name", "Price", "What it does"]);
    for one in &found {
        let price = ["costFromUsd", "price"]
            .iter()
            .find_map(|name| one.get(*name).filter(|value| !value.is_null()))
            .map_or_default(view::cell);
        let about = first_text(one, &["about", "summary", "description"]);
        table.row([
            text(one, "id"),
            first_text(one, &["name", "title"]),
            price,
            about,
        ]);
    }
    let count = found.len();
    let report = Report::list(found)
        .block(Block::Table(table))
        .block(Block::Gap)
        .line(format!(
            "{count} found. `pinler tools show ID` explains one, `pinler run ID` runs it."
        ));
    session.show(&report)
}

fn show(session: &Session, client: &Client, id: &str) -> Outcome {
    let place = place_of(client, id)?;
    let found = client.document(&Request::get(format!("{place}/{}", segment(id))))?;
    let mut report = Report::of(found.clone()).id(id);
    report.blocks = view::blocks(&found);
    session.show(&report)
}

/// `pinler tools people`: reads the switch of people search, or turns it on with its purpose, or off.
fn people(
    session: &Session,
    client: &Client,
    switch: Option<&str>,
    purpose: Option<&str>,
) -> Outcome {
    let found = match switch {
        None => client.document(&Request::get(PEOPLE))?,
        Some(switch) => {
            let client = session.signed_in()?;
            let mut body = json!({ "on": switch == "on" });
            if let Some(purpose) = purpose {
                body["purpose"] = json!(purpose);
            }
            client.document(&Request::new(Method::PUT, PEOPLE).with_body(body))?
        }
    };
    let is_on = found.get("on").and_then(Value::as_bool) == Some(true);
    let state = if is_on {
        format!(
            "People search is on. Its purpose: {}",
            text(&found, "purpose")
        )
    } else {
        "People search is off. An owner turns it on: `pinler tools people on --purpose SENTENCE`."
            .to_owned()
    };
    let changes = found.get("changes").and_then(Value::as_array);
    let has_changes = changes.is_some_and(|changes| !changes.is_empty());
    let mut table = Table::new(&["When", "Who", "Turned", "Purpose"]);
    for change in changes.into_iter().flatten() {
        let turned = if change.get("on").and_then(Value::as_bool) == Some(true) {
            "on"
        } else {
            "off"
        };
        table.row([
            text(change, "changedAt"),
            text(change, "changedBy"),
            turned.to_owned(),
            text(change, "purpose"),
        ]);
    }
    let mut report = Report::of(found).line(state);
    if has_changes {
        report = report.block(Block::Gap).block(Block::Table(table));
    }
    session.show(&report)
}

/// `pinler run`.
pub(crate) fn run(session: &Session, wanted: &RunTool) -> Outcome {
    let client = session.signed_in()?;
    toolbox(session, client)?;
    let typed = typed(&wanted.values)?;
    let mut body = json!({ "input": typed.input });
    let place = place_of(client, &wanted.id)?;
    let at = format!("{place}/{}", segment(&wanted.id));
    if place == TOOLS {
        agree(session, client, &at, &body, typed.max_price)?;
    } else if let Some(most) = typed.max_price {
        body["mostUsd"] = json!(most);
    }
    let request = Request::new(Method::POST, format!("{at}/runs"))
        .with_body(body)
        .header(REQUEST_KEY, request_key()?);
    let answer = client.send(&request)?;
    let status = answer.status;
    let run = answer.json()?;
    let run = if status == 202 && !typed.no_wait {
        follow(session, client, run)?
    } else {
        run
    };
    if let Some(failure) = failed(&run) {
        return Err(failure);
    }
    let mut report = Report::of(run.clone()).id(text(&run, "id"));
    report.blocks = view::blocks(run.get("result").unwrap_or(&run));
    session.show(&report)
}

/// The document of the server, when it has a toolbox.
fn toolbox(session: &Session, client: &Client) -> Outcome<Document> {
    let document = kept::document(client, &session.places.cache, false)?;
    if document.at(&Method::GET, TOOLS).is_some() {
        return Ok(document);
    }
    let document = kept::document(client, &session.places.cache, true)?;
    if document.at(&Method::GET, TOOLS).is_some() {
        return Ok(document);
    }
    Err(Failure::new(Kind::Missing, "This server has no toolbox yet.")
        .next("It comes with a later version of the server. `pinler api list` shows what this one offers."))
}

/// Whether an id names a tool or a job. Both are words with dots, such as `email.find` for a job and
/// `example.email-find` for a tool, so the server tells: an id that is no tool may be a job, and one that is neither is
/// said so plainly.
fn place_of(client: &Client, id: &str) -> Outcome<&'static str> {
    for place in [TOOLS, JOBS] {
        let asked = client.ask(&Request::get(format!("{place}/{}", segment(id))))?;
        if asked.status != 404 {
            return Ok(place);
        }
    }
    Err(Failure::new(
        Kind::Missing,
        format!("There is no tool or job named {id}."),
    )
    .next("`pinler tools search WORDS` finds tools, `pinler tools jobs WORDS` finds jobs."))
}

fn segment(id: &str) -> String {
    url::form_urlencoded::byte_serialize(id.as_bytes()).collect()
}

/// What was typed behind the id of a tool.
#[derive(Debug, Default)]
struct Typed {
    input: Map<String, Value>,
    max_price: Option<f64>,
    no_wait: bool,
}

/// The values of the run, from `--input FILE` and then from flags, and the flags of `pinler run` itself.
fn typed(words: &[String]) -> Outcome<Typed> {
    let mut typed = Typed::default();
    let mut flags = Map::new();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let Some(flag) = word.strip_prefix("--") else {
            return Err(Failure::usage(format!("`{word}` has no name."))
                .next("Values are given with their name: --name value."));
        };
        if flag == "no-wait" {
            typed.no_wait = true;
            continue;
        }
        let (name, value) = if let Some((name, value)) = flag.split_once('=') {
            (name.to_owned(), value.to_owned())
        } else {
            let value = words
                .next()
                .ok_or_else(|| Failure::usage(format!("--{flag} needs a value.")))?;
            (flag.to_owned(), value.clone())
        };
        match name.as_str() {
            "input" => typed.input = from_file(&value)?,
            "max-price" => {
                let most = value
                    .parse()
                    .map_err(|_| Failure::usage("--max-price takes a number."))?;
                typed.max_price = Some(most);
            }
            _ => {
                let value = serde_json::from_str(&value).unwrap_or(Value::String(value));
                flags.insert(camel(&name), value);
            }
        }
    }
    typed.input.extend(flags);
    Ok(typed)
}

fn from_file(name: &str) -> Outcome<Map<String, Value>> {
    let text = files::text_of(name)?;
    let read: Value = serde_json::from_str(&text)
        .map_err(|error| Failure::usage(format!("What --input names is not JSON: {error}")))?;
    read.as_object()
        .cloned()
        .ok_or_else(|| Failure::usage("What --input names must hold a JSON object."))
}

/// `max-results` as the tools name it: `maxResults`. A name without dashes stays as it is.
fn camel(name: &str) -> String {
    let mut parts = name.split('-');
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |mut whole, part| {
        let mut letters = part.chars();
        whole.extend(letters.next().map(|letter| letter.to_ascii_uppercase()));
        whole.extend(letters);
        whole
    })
}

/// Shows the price and asks for a yes when the run costs money. A price above `--max-price` is refused here, since a
/// run of one tool takes no highest price of its own.
fn agree(session: &Session, client: &Client, at: &str, body: &Value, most: Option<f64>) -> Outcome {
    let request = Request::new(Method::POST, format!("{at}/price")).with_body(body.clone());
    let priced = match client.document(&request) {
        Ok(priced) => priced,
        Err(failure) if failure.kind == Kind::Missing => return Ok(()),
        Err(failure) => return Err(failure),
    };
    let usd = priced.get("mostUsd").and_then(Value::as_f64);
    let parts = price_parts(&priced, usd);
    if parts.is_empty() {
        return Ok(());
    }
    let price = parts.join(", ");
    if let Some(most) = most {
        match usd {
            Some(usd) if usd > most => {
                let sentence =
                    format!("This run may cost {usd} USD, more than --max-price {most}.");
                return Err(Failure::new(Kind::Limit, sentence));
            }
            Some(_) => {}
            None => {
                let sentence = format!(
                    "This run costs {price}, which has no price in US dollars to hold to --max-price {most}."
                );
                return Err(Failure::new(Kind::Limit, sentence));
            }
        }
    }
    session.confirm(&format!("This run costs {price}."))
}

/// What a run may cost, in each way the toolbox counts it; nothing when it is free.
fn price_parts(priced: &Value, usd: Option<f64>) -> Vec<String> {
    let listed = |name: &str| {
        priced
            .get(name)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let own = listed("mostOwn").into_iter().filter_map(|money| {
        let amount = money.get("amount").and_then(Value::as_f64)?;
        Some(format!("{amount} {}", text(&money, "currency")))
    });
    let counted = listed("most").into_iter().filter_map(|counted| {
        let amount = counted.get("amount").and_then(Value::as_f64)?;
        Some(
            format!("{amount} {}", text(&counted, "unit"))
                .trim()
                .to_owned(),
        )
    });
    match usd {
        Some(usd) if usd <= 0.0 => Vec::new(),
        Some(usd) => std::iter::once(format!("{usd} USD")).chain(own).collect(),
        None => own.chain(counted).collect(),
    }
}

fn follow(session: &Session, client: &Client, run: Value) -> Outcome<Value> {
    let began = Instant::now();
    let screen = session.screen();
    let mut run = run;
    while WORKING.contains(&state_of(&run).as_str()) {
        let id = text(&run, "id");
        if began.elapsed() >= LONGEST {
            screen.progress_ends();
            return Err(Failure::new(
                Kind::Limit,
                format!("The run {id} did not end in time. It goes on."),
            )
            .with("runId", id));
        }
        screen.progress(&format!(
            "{} {}, {} s",
            text(&run, "tool"),
            state_of(&run),
            began.elapsed().as_secs()
        ));
        thread::sleep(Duration::from_secs(2));
        run = client.document(&Request::get(format!("{RUNS}/{}", segment(&id))))?;
    }
    screen.progress_ends();
    Ok(run)
}

/// The state of a run: `working`, `found`, `nothing` or `failed`.
fn state_of(run: &Value) -> String {
    first_text(run, &["state", "status"])
}

fn failed(run: &Value) -> Option<Failure> {
    if !FAILED.contains(&state_of(run).as_str()) {
        return None;
    }
    let reason = first_text(run, &["error", "message", "reason"]);
    let reason = if reason.is_empty() {
        "The run failed.".to_owned()
    } else {
        reason
    };
    let failure = Failure::new(Kind::Run, reason).with("run", run.clone());
    Some(failure)
}

fn first_text(value: &Value, names: &[&str]) -> String {
    let found = names.iter().find_map(|name| {
        let text = match value.get(*name)? {
            Value::String(text) => text.clone(),
            Value::Object(inner) => inner.get("message")?.as_str()?.to_owned(),
            _ => return None,
        };
        (!text.is_empty()).then_some(text)
    });
    found.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_become_the_values_of_the_run() {
        let words: Vec<String> = [
            "--query",
            "crm",
            "--max-results=5",
            "--deep",
            "true",
            "--max-price",
            "0.5",
            "--no-wait",
        ]
        .iter()
        .map(|word| (*word).to_owned())
        .collect();
        let typed = typed(&words).expect("read");
        assert_eq!(
            Value::Object(typed.input),
            json!({ "query": "crm", "maxResults": 5, "deep": true })
        );
        assert_eq!(typed.max_price, Some(0.5));
        assert!(typed.no_wait);
    }
}
