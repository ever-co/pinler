// SPDX-License-Identifier: Apache-2.0
//! Puts one member into a JSON settings file of another program and leaves the rest of its text as it was.

use serde_json::Value;

/// The text with `outer.inner` set to `value`. None: the text is no JSON object.
pub(crate) fn with_member(text: &str, outer: &str, inner: &str, value: &Value) -> Option<String> {
    if text.trim().is_empty() {
        let fresh = serde_json::json!({ outer: { inner: value } });
        return Some(serde_json::to_string_pretty(&fresh).ok()? + "\n");
    }
    let parsed: Value = serde_json::from_str(text).ok()?;
    let root = parsed.as_object()?;
    let open = text.find('{')?;
    let changed = match root.get(outer) {
        Some(Value::Object(_)) => {
            let found = members(text, open)?
                .into_iter()
                .find(|one| one.key == outer)?;
            set(text, found.value_start, inner, value, 2)?
        }
        Some(_) => return None,
        None => set(text, open, outer, &serde_json::json!({ inner: value }), 1)?,
    };
    let check: Value = serde_json::from_str(&changed).ok()?;
    (check.get(outer)?.get(inner)? == value).then_some(changed)
}

/// A member of an object in the text.
struct Member {
    key: String,
    value_start: usize,
    value_end: usize,
}

/// Sets `name` in the object that opens at `open`, `depth` levels deep, by its value or as a new first member.
fn set(text: &str, open: usize, name: &str, value: &Value, depth: usize) -> Option<String> {
    let indent = "  ".repeat(depth);
    let written = indented(value, &indent)?;
    let listed = members(text, open)?;
    if let Some(known) = listed.iter().find(|one| one.key == name) {
        return Some(format!(
            "{}{written}{}",
            &text[..known.value_start],
            &text[known.value_end..]
        ));
    }
    let key = serde_json::to_string(name).ok()?;
    let after = if listed.is_empty() { "" } else { "," };
    let closing = if listed.is_empty() {
        format!("\n{}", "  ".repeat(depth - 1))
    } else {
        String::new()
    };
    let member = format!("\n{indent}{key}: {written}{after}{closing}");
    let inside = open + 1;
    let rest = if listed.is_empty() {
        text[inside..].trim_start()
    } else {
        &text[inside..]
    };
    Some(format!("{}{member}{rest}", &text[..inside]))
}

fn indented(value: &Value, indent: &str) -> Option<String> {
    let pretty = serde_json::to_string_pretty(value).ok()?;
    let lines: Vec<String> = pretty
        .lines()
        .enumerate()
        .map(|(index, line)| {
            if index == 0 {
                line.to_owned()
            } else {
                format!("{indent}{line}")
            }
        })
        .collect();
    Some(lines.join("\n"))
}

/// The members of the object that opens at `open`, with where their values stand.
fn members(text: &str, open: usize) -> Option<Vec<Member>> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = open + 1;
    loop {
        at = skip_space(bytes, at);
        match bytes.get(at)? {
            b'}' => return Some(found),
            b',' => at += 1,
            b'"' => {
                let key_end = string_end(bytes, at)?;
                let key: String = serde_json::from_str(&text[at..key_end]).ok()?;
                at = skip_space(bytes, key_end);
                if bytes.get(at)? != &b':' {
                    return None;
                }
                let value_start = skip_space(bytes, at + 1);
                let value_end = value_end(bytes, value_start)?;
                found.push(Member {
                    key,
                    value_start,
                    value_end,
                });
                at = value_end;
            }
            _ => return None,
        }
    }
}

fn skip_space(bytes: &[u8], mut at: usize) -> usize {
    while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    at
}

/// Where the string that starts at `at` ends, after its closing quote.
fn string_end(bytes: &[u8], at: usize) -> Option<usize> {
    let mut index = at + 1;
    loop {
        match bytes.get(index)? {
            b'\\' => index += 2,
            b'"' => return Some(index + 1),
            _ => index += 1,
        }
    }
}

/// Where the value that starts at `at` ends.
fn value_end(bytes: &[u8], at: usize) -> Option<usize> {
    let mut depth = 0_usize;
    let mut index = at;
    loop {
        match bytes.get(index) {
            Some(b'"') => {
                index = string_end(bytes, index)?;
                if depth == 0 {
                    return Some(index);
                }
                continue;
            }
            Some(b'{' | b'[') => depth += 1,
            Some(b'}' | b']' | b',') if depth == 0 => return Some(index),
            Some(b'}' | b']') => {
                depth -= 1;
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            Some(_) => {}
            None => return (depth == 0).then_some(index),
        }
        index += 1;
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn server() -> Value {
        json!({ "command": "pinler", "args": ["mcp"] })
    }

    #[test]
    fn a_new_file_gets_the_member() {
        let text = with_member("", "mcpServers", "pinler", &server()).expect("written");
        let read: Value = serde_json::from_str(&text).expect("JSON");
        assert_eq!(read, json!({ "mcpServers": { "pinler": server() } }));
    }

    #[test]
    fn the_rest_of_the_file_keeps_its_order_and_its_words() {
        let text = "{\n  \"zebra\": 1,\n  \"mcpServers\": {\n    \"other\": { \"url\": \"https://example.com/a,b}\" }\n  },\n  \"alpha\": [1, {\"b\": \"}\"}]\n}\n";
        let changed = with_member(text, "mcpServers", "pinler", &server()).expect("written");
        assert!(
            changed.starts_with("{\n  \"zebra\": 1,\n  \"mcpServers\": {\n    \"pinler\": {\n"),
            "{changed}"
        );
        assert!(
            changed.ends_with("\"alpha\": [1, {\"b\": \"}\"}]\n}\n"),
            "{changed}"
        );
        let read: Value = serde_json::from_str(&changed).expect("JSON");
        assert_eq!(
            read["mcpServers"]["other"]["url"],
            "https://example.com/a,b}"
        );
        let again = with_member(
            &changed,
            "mcpServers",
            "pinler",
            &json!({ "command": "other" }),
        )
        .expect("written");
        let read: Value = serde_json::from_str(&again).expect("JSON");
        assert_eq!(read["mcpServers"]["pinler"], json!({ "command": "other" }));
        assert_eq!(again.matches("\"pinler\"").count(), 1);
    }

    #[test]
    fn an_object_without_the_outer_member_gets_it() {
        for text in ["{}", "{ \"theme\": \"dark\" }"] {
            let changed = with_member(text, "mcpServers", "pinler", &server()).expect("written");
            let read: Value = serde_json::from_str(&changed).expect("JSON");
            assert_eq!(read["mcpServers"]["pinler"], server());
        }
    }

    #[test]
    fn what_is_no_object_is_left_alone() {
        assert!(with_member("[1]", "mcpServers", "pinler", &server()).is_none());
        assert!(with_member("{ \"mcpServers\": 3 }", "mcpServers", "pinler", &server()).is_none());
        assert!(with_member("{ broken", "mcpServers", "pinler", &server()).is_none());
    }
}
