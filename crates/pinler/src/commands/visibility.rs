// SPDX-License-Identifier: Apache-2.0
//! `pinler visibility`: what answer engines say about a brand. Each verb is an operation of the API, and `run` is two:
//! it reads what asking a prompt now costs, and asks only for the amount that was agreed to.

use serde_json::{Value, json};
use ureq::http::Method;

use super::cost::dollars;
use super::runs::{list, text};
use super::verbs::{self, VISIBILITY};
use crate::base::client::Request;
use crate::base::failure::{Failure, Kind, Outcome};
use crate::base::screen::{Block, Report};
use crate::base::table::Table;
use crate::session::Session;

/// Runs `pinler visibility`.
pub(crate) fn run(session: &Session, words: &[String]) -> Outcome {
    match words.split_first() {
        Some((first, rest)) if first == "run" && !asks_for_help(rest) => ask_now(session, rest),
        _ => verbs::run(session, "visibility", VISIBILITY, words),
    }
}

fn asks_for_help(words: &[String]) -> bool {
    words
        .iter()
        .any(|word| matches!(word.as_str(), "--help" | "-h"))
}

/// Asks the engines of a project one prompt now, for the price that was agreed to.
fn ask_now(session: &Session, words: &[String]) -> Outcome {
    let Wanted { prompt, project } = wanted(words)?;
    let client = session.signed_in()?;
    let project = session.project(project.as_deref())?;
    let path = format!(
        "/v1/projects/{}/visibility/prompts/{prompt}/run",
        project.id
    );
    let price = client.document(&Request::get(path.clone()))?;
    let engines = list(&price, "engines");
    let (left_out, asked): (Vec<&Value>, Vec<&Value>) = engines
        .iter()
        .partition(|one| one.get("leftOut").is_some_and(|why| !why.is_null()));
    let why = left_out
        .iter()
        .map(|one| format!("{}: {}", text(one, "title"), text(one, "sentence")));
    if asked.is_empty() {
        let failure = Failure::new(Kind::Refused, "No engine can be asked now.");
        return Err(why.fold(failure, Failure::next));
    }
    let total = price.get("totalMicros").and_then(Value::as_u64);
    let total = total.ok_or_else(|| {
        Failure::new(Kind::Server, "The server gave no price for this run.")
            .next("Nothing was asked.")
    })?;
    let count = match asked.len() {
        1 => "1 engine".to_owned(),
        many => format!("{many} engines"),
    };
    let what = format!(
        "This asks {count} once and costs at most {}.",
        dollars(total)
    );
    session.confirm(&what)?;
    let request = Request::new(Method::POST, path).with_body(json!({ "priceMicros": total }));
    let done = client.document(&request)?;
    let mut table = Table::new(&["Engine", "State", "Due"]);
    for slot in list(&done, "slots") {
        table.row([
            text(slot, "route"),
            text(slot, "state"),
            text(slot, "dueAt"),
        ]);
    }
    let mut report = Report::of(done.clone()).block(Block::Table(table));
    for line in why {
        report = report.line(line);
    }
    session.show(&report.line(format!(
        "`pinler visibility slots {prompt}` shows how each ended."
    )))
}

/// What `pinler visibility run` takes.
#[derive(Debug, PartialEq, Eq)]
struct Wanted {
    prompt: String,
    project: Option<String>,
}

fn wanted(words: &[String]) -> Outcome<Wanted> {
    let (mut prompt, mut project) = (None, None);
    let mut words = words.iter();
    while let Some(word) = words.next() {
        if word == "--project" {
            let named = words.next();
            let named = named.ok_or_else(|| Failure::usage("--project needs a value."))?;
            project = Some(named.clone());
        } else if let Some(named) = word.strip_prefix("--project=") {
            project = Some(named.to_owned());
        } else if word.starts_with('-') || prompt.is_some() {
            return Err(
                Failure::usage(format!("`pinler visibility run` takes no {word}."))
                    .next("It takes the id of a prompt, and --project."),
            );
        } else {
            prompt = Some(word.clone());
        }
    }
    let is_id = |typed: &String| {
        typed
            .chars()
            .all(|one| one.is_ascii_hexdigit() || one == '-')
    };
    let prompt = prompt.filter(is_id).ok_or_else(|| {
        Failure::usage("Which prompt? `pinler visibility run ID` takes its id.")
            .next("`pinler visibility prompts` shows them.")
    })?;
    Ok(Wanted { prompt, project })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROMPT: &str = "5c1d7a52-0d3c-4a7e-9d41-2f6f0f1f9c11";

    fn words(typed: &[&str]) -> Vec<String> {
        typed.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn a_run_takes_the_id_of_a_prompt_and_a_project() {
        let read = wanted(&words(&[PROMPT, "--project", "example.com"])).expect("read");
        assert_eq!(read.prompt, PROMPT);
        assert_eq!(read.project.as_deref(), Some("example.com"));
        assert_eq!(
            wanted(&words(&["--project=example.com", PROMPT])).ok(),
            Some(read)
        );
        for wrong in [&["best booking app"][..], &[], &[PROMPT, "--engine", "x"]] {
            assert!(wanted(&words(wrong)).is_err(), "{wrong:?}");
        }
    }
}
