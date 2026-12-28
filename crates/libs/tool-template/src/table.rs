// SPDX-License-Identifier: Apache-2.0

use serde_json::{Map, Value};

/// A table with its names in the first line becomes a list of objects. A cell in quotes may hold separators, quotes and line
/// ends.
pub(crate) fn rows_of(text: &str, separator: char) -> Vec<Value> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = cells_of(text, separator).into_iter();
    let names: Vec<String> = match lines.next() {
        Some(names) => names.iter().map(|name| name.trim().to_owned()).collect(),
        None => return Vec::new(),
    };
    let row = |cells: Vec<String>| {
        let mut cells = cells.into_iter();
        let members = names.iter().map(|name| {
            let cell = cells.next().unwrap_or_default();
            (name.clone(), Value::String(cell))
        });
        Value::Object(members.collect::<Map<_, _>>())
    };
    lines.map(row).collect()
}

/// The cells of every line that holds something.
fn cells_of(text: &str, separator: char) -> Vec<Vec<String>> {
    let mut lines = Vec::new();
    let mut line = Vec::new();
    let mut cell = String::new();
    let mut is_quoted = false;
    let mut signs = text.chars().peekable();
    while let Some(sign) = signs.next() {
        if is_quoted {
            if sign != '"' {
                cell.push(sign);
            } else if signs.next_if_eq(&'"').is_some() {
                cell.push('"');
            } else {
                is_quoted = false;
            }
        } else if sign == '"' && cell.is_empty() {
            is_quoted = true;
        } else if sign == separator {
            line.push(std::mem::take(&mut cell));
        } else if sign == '\n' {
            line.push(without_return(std::mem::take(&mut cell)));
            lines.push(std::mem::take(&mut line));
        } else {
            cell.push(sign);
        }
    }
    if !cell.is_empty() || !line.is_empty() {
        line.push(without_return(cell));
        lines.push(line);
    }
    lines.retain(|cells| cells.iter().any(|cell| !cell.is_empty()));
    lines
}

fn without_return(mut cell: String) -> String {
    if cell.ends_with('\r') {
        cell.pop();
    }
    cell
}
