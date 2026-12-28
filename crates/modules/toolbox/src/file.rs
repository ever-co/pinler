// SPDX-License-Identifier: Apache-2.0
//! The result of a run as a file: JSON as it is kept, or CSV with one line for each row.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

/// Signs that make a spreadsheet read a cell as a formula.
const FORMULA_SIGNS: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];
/// The most columns a file has; a result with more is given as JSON only.
pub(crate) const MOST_COLUMNS: usize = 200;
/// The most a file holds, in bytes.
pub(crate) const LARGEST_FILE: usize = 32 * 1024 * 1024;

/// The result as CSV: a header with every member that some row has, in the order the rows give them, and one line for
/// each row. A single result is one row. A value that is a list or an object is written as JSON. Nothing when it would
/// have more than [`MOST_COLUMNS`] columns or more than [`LARGEST_FILE`] bytes.
pub(crate) fn csv(result: &Value) -> Option<String> {
    let rows: Vec<&Map<String, Value>> = match result {
        Value::Array(rows) => rows.iter().filter_map(Value::as_object).collect(),
        Value::Object(row) => vec![row],
        _ => Vec::new(),
    };
    let mut columns: Vec<&str> = Vec::new();
    let mut seen = BTreeSet::new();
    for row in &rows {
        for name in row.keys() {
            if seen.insert(name.as_str()) {
                columns.push(name);
            }
        }
        if columns.len() > MOST_COLUMNS {
            return None;
        }
    }
    let mut written = line(columns.iter().map(|name| (*name).to_owned()));
    for row in rows {
        let cells = columns
            .iter()
            .map(|name| row.get(*name).map_or_else(String::new, text));
        written.push_str(&line(cells));
        if written.len() > LARGEST_FILE {
            return None;
        }
    }
    Some(written)
}

fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn line(cells: impl Iterator<Item = String>) -> String {
    let cells: Vec<String> = cells.map(|cell| cell_of(&cell)).collect();
    format!("{}\r\n", cells.join(","))
}

/// One cell: quoted where it holds a comma, a quote or a line break, and kept from being read as a formula.
fn cell_of(text: &str) -> String {
    let guarded = if text.starts_with(FORMULA_SIGNS) {
        format!("'{text}")
    } else {
        text.to_owned()
    };
    if guarded.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn rows_become_lines_under_every_column() {
        let result = json!([
            { "name": "Roe Bakery", "domain": "roe.example.com" },
            { "name": "Doe, \"Fine\" Foods", "phones": ["1", "2"], "note": "=1+1" }
        ]);
        let expected = "domain,name,note,phones\r\nroe.example.com,Roe Bakery,,\r\n,\"Doe, \"\"Fine\"\" Foods\",'=1+1,\"[\"\"1\"\",\"\"2\"\"]\"\r\n";
        assert_eq!(csv(&result).as_deref(), Some(expected));
        let one = csv(&json!({ "title": "About" }));
        assert_eq!(one.as_deref(), Some("title\r\nAbout\r\n"));
        assert_eq!(csv(&Value::Null).as_deref(), Some("\r\n"));
    }

    #[test]
    fn a_result_with_too_many_columns_is_no_csv() {
        let wide: Map<String, Value> = (0..=MOST_COLUMNS)
            .map(|at| (format!("c{at}"), json!(at)))
            .collect();
        assert_eq!(csv(&Value::Object(wide)), None);
        let cell = "x".repeat(1024 * 1024);
        let tall: Vec<Value> = (0..40).map(|_| json!({ "text": cell })).collect();
        assert_eq!(csv(&Value::Array(tall)), None, "a file of more than 32 MB");
    }
}
