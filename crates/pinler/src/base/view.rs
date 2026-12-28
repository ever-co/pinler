// SPDX-License-Identifier: Apache-2.0
//! Any document as words and tables, for answers no command has a view of its own for.

use serde_json::{Map, Value};

use super::screen::Block;
use super::table::Table;

/// The members a person looks for first, in this order.
const FIRST: [&str; 18] = [
    "id",
    "name",
    "title",
    "label",
    "keyword",
    "domain",
    "url",
    "status",
    "state",
    "kind",
    "priority",
    "score",
    "value",
    "position",
    "total",
    "count",
    "summary",
    "createdAt",
];
const MOST_COLUMNS: usize = 6;

/// The blocks for a document.
pub(crate) fn blocks(document: &Value) -> Vec<Block> {
    match document {
        Value::Array(entries) => vec![list(entries)],
        Value::Object(members) => object(members),
        other => vec![Block::Line(cell(other))],
    }
}

fn object(members: &Map<String, Value>) -> Vec<Block> {
    let mut facts = Vec::new();
    let mut later = Vec::new();
    for name in in_order(members.keys().map(String::as_str)) {
        let value = &members[name];
        let is_table = value
            .as_array()
            .is_some_and(|entries| entries.iter().any(Value::is_object));
        let has_members = value.as_object().is_some_and(|inner| !inner.is_empty());
        if is_table || has_members {
            later.push(Block::Heading(words(name)));
            later.extend(match value {
                Value::Object(inner) => vec![Block::Facts(flat(inner))],
                other => blocks(other),
            });
        } else {
            facts.push((words(name), cell(value)));
        }
    }
    let mut blocks = Vec::new();
    if !facts.is_empty() {
        blocks.push(Block::Facts(facts));
    }
    blocks.extend(later);
    blocks
}

fn flat(members: &Map<String, Value>) -> Vec<(String, String)> {
    let names = in_order(members.keys().map(String::as_str));
    names
        .into_iter()
        .map(|name| (words(name), cell(&members[name])))
        .collect()
}

/// Entries as a table, or one per line when they are no objects.
pub(crate) fn list(entries: &[Value]) -> Block {
    if entries.is_empty() {
        return Block::Line("Nothing is here yet.".to_owned());
    }
    let objects: Vec<&Map<String, Value>> = entries.iter().filter_map(Value::as_object).collect();
    if objects.len() < entries.len() {
        let lines: Vec<String> = entries.iter().map(cell).collect();
        return Block::Text(lines.join("\n"));
    }
    let columns = columns(&objects);
    let is_number = |name: &&str| {
        let mut values = objects.iter().filter_map(|one| one.get(*name));
        values.all(|value| value.is_number() || value.is_null())
    };
    let headings: Vec<String> = columns
        .iter()
        .map(|name| {
            let mark = if is_number(name) { "#" } else { "" };
            format!("{mark}{}", words(name))
        })
        .collect();
    let headings: Vec<&str> = headings.iter().map(String::as_str).collect();
    let mut table = Table::new(&headings);
    for one in &objects {
        let cells = columns.iter().map(|name| one.get(*name).map(cell));
        table.row(cells.map(Option::unwrap_or_default));
    }
    Block::Table(table)
}

/// The members worth a column: short values that at least one entry has.
fn columns<'a>(entries: &[&'a Map<String, Value>]) -> Vec<&'a str> {
    let mut names: Vec<&str> = Vec::new();
    for entry in entries {
        for (name, value) in *entry {
            let is_short = !matches!(value, Value::Null | Value::Object(_) | Value::Array(_));
            if is_short && !names.contains(&name.as_str()) {
                names.push(name);
            }
        }
    }
    let mut names = in_order(names.into_iter());
    names.truncate(MOST_COLUMNS);
    names
}

fn in_order<'a>(names: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut names: Vec<&str> = names.collect();
    let place = |name: &str| FIRST.iter().position(|first| *first == name);
    names.sort_by_key(|name| place(name).unwrap_or(FIRST.len()));
    names
}

/// A value in one cell.
pub(crate) fn cell(value: &Value) -> String {
    match value {
        Value::Null => "-".to_owned(),
        Value::Bool(true) => "yes".to_owned(),
        Value::Bool(false) => "no".to_owned(),
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Array(entries) if entries.is_empty() => "none".to_owned(),
        Value::Array(entries) => {
            let cells: Vec<String> = entries.iter().map(cell).collect();
            cells.join(", ")
        }
        Value::Object(members) => {
            let cells = members.iter();
            let cells = cells.map(|(name, value)| format!("{}: {}", words(name), cell(value)));
            cells.collect::<Vec<_>>().join(", ")
        }
    }
}

/// `createdAt` as words: `Created at`.
pub(crate) fn words(name: &str) -> String {
    let mut words = String::new();
    for letter in name.chars() {
        if words.is_empty() {
            words.extend(letter.to_uppercase());
        } else if letter.is_ascii_uppercase() {
            words.push(' ');
            words.push(letter.to_ascii_lowercase());
        } else if letter == '_' {
            words.push(' ');
        } else {
            words.push(letter);
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_list_becomes_a_table_with_what_matters_first() {
        let entries = [
            json!({ "createdAt": "2026-12-20", "id": "1", "name": "Acme", "deep": { "a": 1 }, "pages": 3 }),
            json!({ "id": "2", "name": "Beta", "note": null }),
        ];
        let Block::Table(table) = list(&entries) else {
            panic!("no table");
        };
        let lines = table.lines(None);
        assert_eq!(lines[0], "ID  NAME  CREATED AT  PAGES");
        assert_eq!(lines[1], "1   Acme  2026-12-20      3");
        assert_eq!(lines.len(), 3);
    }

    #[test]
    fn an_object_becomes_facts_and_tables() {
        let document =
            json!({ "id": "1", "done": true, "runs": [{ "id": "r" }], "tags": ["a", "b"] });
        let blocks = blocks(&document);
        let Block::Facts(facts) = &blocks[0] else {
            panic!("no facts");
        };
        let said = |name: &str| facts.iter().find(|(known, _)| known == name);
        assert_eq!(said("Done").map(|(_, value)| value.as_str()), Some("yes"));
        assert_eq!(said("Tags").map(|(_, value)| value.as_str()), Some("a, b"));
        assert_eq!(blocks[1], Block::Heading("Runs".to_owned()));
        assert_eq!(blocks.len(), 3);
    }
}
