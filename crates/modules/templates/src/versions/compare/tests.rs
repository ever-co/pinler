// SPDX-License-Identifier: Apache-2.0
//! Stored differences, each as a person reads it: `[-went-]` and `{+came+}`, `->` before the addresses of links, and in
//! brackets what else is different.

use ever_pinler_templates_api::{Block, Blocks, TemplateText};
use serde::Deserialize;
use serde_json::{Value, json};

use super::*;

const STORED: &str = include_str!("stored.json");

/// The members of a block that hold lines. A line may be written as plain words there.
const LINES: [&str; 3] = ["line", "then", "otherwise"];

#[derive(Deserialize)]
struct Case {
    name: String,
    before: Option<Value>,
    after: Value,
    told: Vec<String>,
}

fn text(blocks: Value) -> TemplateText {
    let blocks: Vec<Block> = serde_json::from_value(widened(blocks)).expect("blocks");
    TemplateText {
        subject: Vec::new(),
        preview: Vec::new(),
        body: Blocks::new(blocks),
    }
}

fn widened(value: Value) -> Value {
    let line = |line: Value| match line {
        Value::Array(pieces) => pieces.into_iter().map(piece).collect(),
        other => other,
    };
    match value {
        Value::Array(all) => all.into_iter().map(widened).collect(),
        Value::Object(members) => {
            let members = members.into_iter().map(|(name, value)| {
                let value = match (name.as_str(), value) {
                    (name, value) if LINES.contains(&name) => line(value),
                    ("items", Value::Array(items)) => items.into_iter().map(line).collect(),
                    (_, value) => widened(value),
                };
                (name, value)
            });
            Value::Object(members.collect())
        }
        other => other,
    }
}

fn piece(piece: Value) -> Value {
    match piece {
        Value::String(text) => json!({ "words": { "text": text } }),
        other => widened(other),
    }
}

fn marked(told: Told, text: &str) -> String {
    match told {
        Told::Same => text.to_owned(),
        Told::Removed => format!("[-{text}-]"),
        Told::Added => format!("{{+{text}+}}"),
    }
}

fn lower(name: impl std::fmt::Debug) -> String {
    format!("{name:?}").to_lowercase()
}

fn line(change: &BlockChange) -> String {
    let mut line = format!(
        "{} {} {}",
        lower(change.what),
        change.place,
        lower(change.kind)
    );
    if change.what == What::Same {
        return line;
    }
    let words = change.words.iter().map(|one| marked(one.told, &one.text));
    let words: String = words.collect();
    if !words.is_empty() {
        line = format!("{line}: {words}");
    }
    let links = change.links.iter();
    let links: String = links.map(|one| marked(one.told, &one.address)).collect();
    if !links.is_empty() {
        line = format!("{line} -> {links}");
    }
    let others: Vec<String> = change.others.iter().map(lower).collect();
    if !others.is_empty() {
        line = format!("{line} ({})", others.join(", "));
    }
    line
}

fn cases() -> Vec<Case> {
    serde_json::from_str(STORED).expect("stored cases")
}

#[test]
fn each_stored_difference_reads_as_it_should() {
    let cases = cases();
    assert!(cases.len() >= 30, "{} cases", cases.len());
    for case in cases {
        let before = case.before.map(text);
        let difference = compare(before.as_ref(), &text(case.after));
        let told: Vec<String> = difference.blocks.iter().map(line).collect();
        assert_eq!(told, case.told, "{}", case.name);
    }
}

/// Every pair of the stored texts, so that no change can hide behind another one.
#[test]
fn two_texts_that_differ_never_read_as_the_same() {
    let texts = cases().into_iter().flat_map(|case| {
        let texts = case.before.into_iter().chain([case.after]);
        texts.map(text).collect::<Vec<_>>()
    });
    let texts: Vec<TemplateText> = texts.collect();
    for one in &texts {
        for other in &texts {
            let difference = compare(Some(one), other);
            let is_silent = difference.blocks.iter().all(|one| one.what == What::Same);
            assert_eq!(is_silent, one == other, "{one:?}\n{other:?}");
            let is_told = |change: &BlockChange| {
                change.what != What::Changed
                    || !change.others.is_empty()
                    || change.words.iter().any(|one| one.told != Told::Same)
                    || change.links.iter().any(|one| one.told != Told::Same)
            };
            assert!(difference.blocks.iter().all(is_told), "{difference:?}");
        }
    }
}

#[test]
fn the_longest_texts_are_compared_in_a_moment() {
    let long = |word: &str| {
        let words = format!("{word} and more ").repeat(1_200);
        let block = json!({ "content": { "text": { "line": [words] } } });
        text(Value::Array(vec![block; 200]))
    };
    let start = std::time::Instant::now();
    let difference = compare(Some(&long("tea")), &long("coffee"));
    assert!(difference.blocks.iter().all(|one| one.what != What::Same));
    let links = |page: &str| {
        let to_a_page = |index| {
            let address = format!("https://slotwise.test/{page}/{index}");
            json!({ "words": { "text": "a ", "link": { "address": { "address": address } } } })
        };
        let line: Vec<Value> = (0..9_000).map(to_a_page).collect();
        text(json!([{ "content": { "text": { "line": line } } }]))
    };
    let difference = compare(Some(&links("one")), &links("two"));
    assert_eq!(difference.blocks[0].links.len(), 18_000);
    // It takes seconds, and more on a busy machine. Each word beside each other word would take many minutes.
    let taken = start.elapsed();
    assert!(taken.as_secs() < 90, "it took {taken:?}");
}
