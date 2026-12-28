// SPDX-License-Identifier: Apache-2.0
//! Made-up answers of the jobs each kind reads, with what is kept of them, and a golden sentence for each happening.
//!
//! The reader here is a small one of its own: it follows the files of `data/kinds` and nothing else, so a mistake of a
//! file shows before the reader of the module exists.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at a file it cannot read"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use ever_pinler_catalog_api::{Catalog, FailureKind, read_bundle};
use ever_pinler_mod_signals::kind::{
    About, FILES, Field, Kind, Read, Reader, Same, Sentences, places,
};
use ever_pinler_mod_signals::post_link::{self, PostLinks};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Map, Value};
use url::Url;

type Row = Map<String, Value>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    kind: String,
    /// Counted from 1.
    read: usize,
    case: String,
    #[serde(default)]
    answer: Vec<Row>,
    #[serde(default)]
    kept: Vec<Row>,
    #[serde(default)]
    counts: Option<Row>,
    #[serde(default)]
    refused: Option<FailureKind>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Said {
    kind: String,
    tells: String,
    n: usize,
    values: Row,
    en: String,
    de: String,
}

fn kinds() -> BTreeMap<String, Kind> {
    FILES
        .iter()
        .map(|(name, text)| ((*name).to_owned(), Kind::read(text).unwrap()))
        .collect()
}

fn cases() -> Vec<Stored> {
    serde_json::from_str(include_str!("answers.json")).unwrap()
}

fn catalog() -> Catalog {
    let kept = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../catalog")
        .join("pinler-catalog.json.zst");
    read_bundle(&fs::read(kept).unwrap()).unwrap().catalog
}

/// The name of a field as the files write it.
fn name(field: Field) -> String {
    let mut name = String::new();
    for letter in format!("{field:?}").chars() {
        if letter.is_ascii_uppercase() && !name.is_empty() {
            name.push('-');
        }
        name.push(letter.to_ascii_lowercase());
    }
    name
}

/// The address of a post without a handle. An address that is of no network of the list stays as it is.
fn without_handle(links: &PostLinks, address: &str) -> Option<String> {
    let parsed = Url::parse(address).ok()?;
    let host = parsed.host_str()?.trim_start_matches("www.").to_owned();
    let network = links
        .networks
        .iter()
        .find(|network| network.hosts.contains(&host))?;
    let rest = &parsed[url::Position::BeforePath..url::Position::AfterQuery];
    network.takes.iter().find_map(|pattern| {
        let id = Regex::new(pattern).unwrap().captures(rest)?["id"].to_owned();
        Some(network.gives.replace("{id}", &id))
    })
}

/// One finding: only the fields of `gives`. `None` when it has no address and its thing has none either, or when nothing
/// tells it from another.
fn kept(kind: &Kind, read: &Read, row: &Row, links: &PostLinks) -> Option<Row> {
    let mut finding = Row::new();
    for (field, from) in &read.gives {
        let beside = read.only_with.get(field);
        if beside.is_some_and(|beside| row.get(beside).is_none_or(Value::is_null)) {
            continue;
        }
        let value = from.all().iter().find_map(|field| row.get(field));
        let Some(value) = value.filter(|value| !value.is_null()) else {
            continue;
        };
        let value = match (*field, value.as_str()) {
            (Field::Text, Some(text)) => {
                let at_most = usize::from(kind.text.unwrap().at_most);
                Value::from(text.chars().take(at_most).collect::<String>())
            }
            (Field::Link, Some(address)) if read.job.as_deref() == Some("social.search") => {
                Value::from(without_handle(links, address)?)
            }
            _ => value.clone(),
        };
        finding.insert(name(*field), value);
    }
    let none = |about: &About| matches!(about, About::Company | About::Topic);
    if !finding.contains_key("link") && read.about.iter().any(none) {
        return None;
    }
    let mut marks = read.same.iter();
    let has = |part: &Same| {
        part.field()
            .is_none_or(|field| finding.contains_key(&name(field)))
    };
    if !read.same.is_empty() && !marks.any(|line| line.iter().all(has)) {
        return None;
    }
    Some(finding)
}

#[test]
fn of_an_answer_only_what_the_file_names_is_kept() {
    let (kinds, links) = (kinds(), PostLinks::read(post_link::FILE).unwrap());
    for case in cases() {
        let message = format!("{}, read {}, {}", case.kind, case.read, case.case);
        let kind = &kinds[&case.kind];
        let read = &kind.reads[case.read - 1];
        if case.refused.is_some() {
            assert!(case.answer.is_empty() && case.kept.is_empty(), "{message}");
            continue;
        }
        if let Some(counts) = &case.counts {
            assert_eq!(&counted(read, &case.answer), counts, "{message}");
        }
        if read.same.is_empty() && !read.gives.contains_key(&Field::Link) {
            continue;
        }
        let found: Vec<Row> = case
            .answer
            .iter()
            .filter_map(|row| kept(kind, read, row, &links))
            // A row that only gives a number has nothing of its own.
            .filter(|finding| !finding.is_empty())
            .collect();
        assert_eq!(found, case.kept, "{message}");
    }
}

fn counted(read: &Read, answer: &[Row]) -> Row {
    let count = |field: &String| match field.as_str() {
        "rows" => Some(Value::from(answer.len())),
        field => answer.first()?.get(field).cloned(),
    };
    read.counts
        .iter()
        .filter_map(|(measure, field)| Some((measure.clone(), count(field)?)))
        .collect()
}

/// The people of these answers are named in each field that can name one. None of them is in what is kept.
#[test]
fn nobody_of_an_answer_is_in_what_is_kept() {
    let people = [
        "Dana",
        "Whitlock",
        "Marcus",
        "Oyelaran",
        "Priya",
        "danabakes",
        "made_up_writer",
        "900 000",
    ];
    let named = |rows: &[Row]| {
        let text = serde_json::to_string(rows).unwrap();
        people.iter().any(|person| text.contains(person))
    };
    let cases = cases();
    let with_people: BTreeSet<_> = cases
        .iter()
        .filter(|case| named(&case.answer))
        .map(|case| (case.kind.clone(), case.read))
        .collect();
    assert!(with_people.len() > 14, "{with_people:?}");
    for case in cases {
        assert!(!named(&case.kept), "{}, read {}", case.kind, case.read);
    }
}

/// Nothing, one, many and a refusal for each kind, and at least nothing, one and a refusal for each read.
#[test]
fn every_read_has_its_answers_in_the_shape_of_its_job() {
    let (kinds, catalog, cases) = (kinds(), catalog(), cases());
    for (kind, file) in &kinds {
        for (place, read) in file.reads.iter().enumerate() {
            if read.with == Reader::OwnNumbers {
                continue;
            }
            let of = |name: &str| {
                let mut cases = cases.iter();
                cases.any(|case| case.kind == *kind && case.read == place + 1 && case.case == name)
            };
            for name in ["nothing", "one", "refused"] {
                assert!(of(name), "{kind}, read {}: {name}", place + 1);
            }
        }
        let many = cases
            .iter()
            .any(|case| case.kind == *kind && case.case == "many");
        assert!(many || kind == "own-numbers", "{kind}: many");
    }
    for case in &cases {
        let read = &kinds[&case.kind].reads[case.read - 1];
        let Some(id) = &read.job else { continue };
        let job = &catalog.jobs[id];
        for row in &case.answer {
            for field in row.keys() {
                let known = job.output.properties.contains(field);
                assert!(
                    known,
                    "{}, read {}: {id} has no {field}",
                    case.kind, case.read
                );
            }
        }
    }
}

/// A number as a language writes it, with separators from a thousand on.
fn written(value: &Value, german: bool) -> String {
    let (thousands, decimal) = if german { ('.', ",") } else { (',', ".") };
    let text = match value {
        Value::Number(number) => number.to_string(),
        Value::String(text) => return text.clone(),
        Value::Object(words) => {
            let language = if german { "de" } else { "en" };
            return words[language].as_str().unwrap().to_owned();
        }
        other => panic!("{other} is no value"),
    };
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let mut grouped = String::new();
    for (place, digit) in whole.chars().enumerate() {
        if place > 0 && (whole.len() - place).is_multiple_of(3) {
            grouped.push(thousands);
        }
        grouped.push(digit);
    }
    if part.is_empty() {
        grouped
    } else {
        format!("{grouped}{decimal}{part}")
    }
}

/// The first sentence whose places all have a value.
fn say(sentences: &Sentences, said: &Said, german: bool) -> String {
    let list = if said.n == 1 {
        &sentences.one
    } else {
        &sentences.many
    };
    let mut values = said.values.clone();
    values.insert("n".to_owned(), Value::from(said.n));
    let sentence = list
        .iter()
        .find(|sentence| places(sentence).all(|place| values.contains_key(place)))
        .unwrap_or_else(|| panic!("{}, {}: nothing to say", said.kind, said.tells));
    let mut text = sentence.clone();
    for (place, value) in &values {
        text = text.replace(&format!("{{{place}}}"), &written(value, german));
    }
    text
}

#[test]
fn every_happening_reads_as_written_down() {
    let kinds = kinds();
    let golden: Vec<Said> = serde_json::from_str(include_str!("sentences.json")).unwrap();
    let mut heard = BTreeSet::new();
    for said in &golden {
        let sentences = &kinds[&said.kind].tells[&said.tells].sentences;
        assert_eq!(say(&sentences.en, said, false), said.en);
        assert_eq!(say(&sentences.de, said, true), said.de);
        heard.insert((said.kind.clone(), said.tells.clone(), said.n == 1));
    }
    for (name, kind) in &kinds {
        for told in kind.tells.keys() {
            for one in [true, false] {
                let known = heard.contains(&(name.clone(), told.clone(), one));
                // A page is gone once: there is never more than one of it.
                assert!(
                    known || told == "gone",
                    "{name}, {told}: no golden sentence"
                );
            }
        }
    }
}
