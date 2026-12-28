// SPDX-License-Identifier: Apache-2.0
//! The files of a workspace's own service hold no key: they are kept as they are written, listed to everybody who reads
//! the workspace's tools and exported with its data. A key belongs in the fields of a connection.

use ever_pinler_catalog_api::{FollowUp, Named, Problem, Provider, Request, Tool};
use ever_pinler_tool_template::Template;
use serde_json::Value;

/// What a fixed value in a place for a key is told.
const NO_FIXED_KEY: &str = "holds a fixed value where a key goes; a key belongs in access.fields, which a connection \
                            fills in, and a service of a workspace works without keys until connections come";
/// What a credential sent without a field is told.
const SEND_A_FIELD: &str = "must name the field it sends, such as ${access.key}";
/// What a default of a field for a key is told.
const NO_DEFAULT_KEY: &str = "a field that holds a key has no default";
/// Words that may stand before the value of a credential.
const SCHEMES: [&str; 3] = ["bearer", "basic", "token"];
/// Parts of a name that say a key goes there.
const KEY_WORDS: [&str; 5] = ["key", "token", "secret", "password", "cookie"];
/// How deep a body is looked into.
const DEEPEST: usize = 16;

/// The places of the provider file that hold a fixed key.
pub(crate) fn provider_problems(file: &str, provider: &Provider) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (name, value) in provider.headers.iter() {
        if is_key_name(name) && is_fixed_text(value) {
            problems.push(Problem::at(file, &format!("headers.{name}"), NO_FIXED_KEY));
        }
    }
    address_problems(&mut problems, file, "origin", &provider.origin);
    for origin in &provider.extra_origins {
        address_problems(&mut problems, file, "extraOrigins", origin);
    }
    for field in &provider.access.fields {
        if field.default.is_some() && (field.secret || is_key_name(&field.id)) {
            let place = format!("access.fields.{}.default", field.id);
            problems.push(Problem::at(file, &place, NO_DEFAULT_KEY));
        }
    }
    for send in &provider.access.send.0 {
        for (place, text) in [("as", &send.text), ("password", &send.password)] {
            if text.as_deref().is_some_and(names_nothing) {
                let place = format!("access.send.{place}");
                problems.push(Problem::at(file, &place, SEND_A_FIELD));
            }
        }
    }
    problems
}

/// The places of a tool file that hold a fixed key.
pub(crate) fn tool_problems(file: &str, tool: &Tool) -> Vec<Problem> {
    let mut problems = Vec::new();
    if let Some(request) = &tool.request {
        request_problems(&mut problems, file, request);
    }
    if let Some(wait) = &tool.wait {
        let follow_ups = [
            ("wait.poll", Some(&wait.poll)),
            ("wait.result", wait.result.as_ref()),
        ];
        for (place, follow_up) in follow_ups {
            let Some(FollowUp::Request(follow_up)) = follow_up else {
                continue;
            };
            named_problems(
                &mut problems,
                file,
                &format!("{place}.query"),
                &follow_up.query,
            );
            address_problems(
                &mut problems,
                file,
                &format!("{place}.path"),
                &follow_up.path,
            );
            if let Some(body) = &follow_up.body {
                body_problems(&mut problems, file, &format!("{place}.body"), body, 0);
            }
        }
    }
    problems
}

fn request_problems(problems: &mut Vec<Problem>, file: &str, request: &Request) {
    named_problems(problems, file, "request.query", &request.query);
    named_problems(problems, file, "request.headers", &request.headers);
    for (place, fields) in [
        ("request.form", &request.form),
        ("request.parts", &request.parts),
    ] {
        if let Some(fields) = fields {
            named_problems(problems, file, place, fields);
        }
    }
    address_problems(problems, file, "request.path", &request.path);
    if let Some(origin) = &request.origin {
        address_problems(problems, file, "request.origin", origin);
    }
    if let Some(body) = &request.body {
        body_problems(problems, file, "request.body", body, 0);
    }
    if let Some(raw) = &request.raw {
        let read = serde_json::from_str::<Value>(raw).ok();
        match read {
            Some(body) => body_problems(problems, file, "request.raw", &body, 0),
            None => pairs_problems(problems, file, "request.raw", raw),
        }
    }
}

fn named_problems(problems: &mut Vec<Problem>, file: &str, place: &str, named: &Named<Value>) {
    for (name, value) in named.iter() {
        if is_key_name(name) && is_fixed(value) {
            problems.push(Problem::at(file, &format!("{place}.{name}"), NO_FIXED_KEY));
        }
    }
}

fn body_problems(problems: &mut Vec<Problem>, file: &str, place: &str, body: &Value, depth: usize) {
    if depth > DEEPEST {
        return;
    }
    match body {
        Value::Object(members) => {
            for (name, value) in members {
                let inner = format!("{place}.{name}");
                if is_key_name(name) && is_fixed(value) {
                    problems.push(Problem::at(file, &inner, NO_FIXED_KEY));
                }
                if value.is_object() || value.is_array() {
                    body_problems(problems, file, &inner, value, depth + 1);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                body_problems(problems, file, place, item, depth + 1);
            }
        }
        _ => {}
    }
}

/// A query written into an address, such as `/search?key=abc`.
fn address_problems(problems: &mut Vec<Problem>, file: &str, place: &str, address: &str) {
    if let Some((_, query)) = address.split_once('?') {
        pairs_problems(problems, file, place, query);
    }
}

fn pairs_problems(problems: &mut Vec<Problem>, file: &str, place: &str, pairs: &str) {
    for pair in pairs.split('&') {
        let Some((name, value)) = pair.split_once('=') else {
            continue;
        };
        if is_key_name(name) && is_fixed_text(value) {
            problems.push(Problem::at(file, &format!("{place}.{name}"), NO_FIXED_KEY));
        }
    }
}

/// Whether a name says a key goes there: `Authorization`, a cookie, or a word of it such as `api_key`, `apiKey`,
/// `X-Auth-Token` or `client_secret`. `keyword` is no such name.
fn is_key_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.contains("authorization") {
        return true;
    }
    words_of(name).iter().any(|word| {
        let word = word.to_ascii_lowercase();
        KEY_WORDS.iter().any(|key| word.ends_with(key))
    })
}

/// The words of a name split at anything but letters and digits, and before a capital letter after a small one.
fn words_of(name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut before: Option<char> = None;
    for one in name.chars() {
        let starts =
            before.is_some_and(|before| before.is_ascii_lowercase()) && one.is_ascii_uppercase();
        if (!one.is_ascii_alphanumeric() || starts) && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if one.is_ascii_alphanumeric() {
            word.push(one);
        }
        before = Some(one);
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// Whether a value is written into the file rather than filled in: a number, a text with no `${...}` or with more than
/// the name of a scheme beside it, or a value worked out with `$from`.
fn is_fixed(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) => is_fixed_text(text),
        Value::Array(items) => items.iter().any(is_fixed),
        Value::Bool(_) | Value::Number(_) | Value::Object(_) => true,
    }
}

fn is_fixed_text(text: &str) -> bool {
    let Ok(template) = Template::read(text) else {
        return true;
    };
    if template.names().next().is_none() {
        return !text.trim().is_empty();
    }
    let fixed: String = template.fixed().collect();
    let mut words = fixed.split_whitespace();
    words.any(|word| !SCHEMES.contains(&word.to_ascii_lowercase().as_str()))
}

fn names_nothing(text: &str) -> bool {
    Template::read(text).map_or(true, |template| template.names().next().is_none())
}

#[cfg(test)]
mod tests {
    use ever_pinler_catalog_api::{read_provider, read_tool};

    use super::*;

    const PROVIDER: &str = "kind: provider
version: 1
id: zeta
title: Zeta
about: Made up for tests.
home: https://zeta.test
docs: https://zeta.test/docs
areas: [web]
origin: https://api.zeta.test
access: { way: none }
terms: { resale: unclear, source: https://zeta.test/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

    const TOOL: &str = "kind: tool
version: 1
id: zeta.page-read
does: page.text.read
title: Read a page with Zeta
about: Gives the text of a page.
effect: read
input: { type: object, required: [url], properties: { url: { type: string }, keyword: { type: string }, cursor: { type: string } } }
request: { method: GET, path: /read, query: { url: \"${input.url}\" } }
answer: { form: json, job: { text: text } }
price: { per: free, source: https://zeta.test/terms, checked: 2026-12-20 }
checked: 2026-12-20
";

    fn places(problems: &[Problem]) -> Vec<String> {
        let mut places: Vec<String> = problems
            .iter()
            .map(|problem| problem.field.clone().unwrap_or_default())
            .collect();
        places.sort();
        places
    }

    fn tool_with(request: &str) -> Vec<String> {
        let text = TOOL.replace(
            "request: { method: GET, path: /read, query: { url: \"${input.url}\" } }",
            request,
        );
        let tool = read_tool("zeta/tools/page-read.yaml", &text).expect("a tool");
        places(&tool_problems("page-read.yaml", &tool))
    }

    #[test]
    fn a_fixed_key_in_a_header_query_body_or_address_is_refused() {
        let request = "request:
  method: POST
  path: /read?api_key=abc123&lang=en
  query: { url: \"${input.url}\", apiKey: abc123, keyword: seo, pageToken: \"${input.cursor}\" }
  headers: { Authorization: Bearer abc123, X-Auth-Token: \"t-${input.cursor}\", Cookie: session=abc }
  body: { settings: { client_secret: abc123 }, list: [{ token: 42 }], text: \"${input.url}\" }";
        assert_eq!(
            tool_with(request),
            [
                "request.body.list.token",
                "request.body.settings.client_secret",
                "request.headers.Authorization",
                "request.headers.Cookie",
                "request.headers.X-Auth-Token",
                "request.path.api_key",
                "request.query.apiKey",
            ]
        );
    }

    #[test]
    fn a_key_filled_in_from_the_input_or_a_scheme_before_it_is_no_fixed_key() {
        let request = "request:
  method: GET
  path: /read
  query: { url: \"${input.url}\", pageToken: \"${input.cursor}\", keyword: seo }
  headers: { Authorization: \"Bearer ${input.cursor}\" }";
        assert_eq!(tool_with(request), Vec::<String>::new());
    }

    #[test]
    fn a_provider_sends_only_the_fields_of_a_connection() {
        let text = PROVIDER.replace(
            "access: { way: none }",
            "headers: { X-Api-Key: abc123, Accept: application/json }
access:
  way: key
  fields: [{ id: key, label: Key, secret: true, default: abc123 }]
  send: [{ header: Authorization, as: Bearer abc123 }, { query: key, as: \"${access.key}\" }]",
        );
        let provider = read_provider("zeta/provider.yaml", &text).expect("a provider");
        assert_eq!(
            places(&provider_problems("provider.yaml", &provider)),
            [
                "access.fields.key.default",
                "access.send.as",
                "headers.X-Api-Key"
            ]
        );
        let plain = read_provider("zeta/provider.yaml", PROVIDER).expect("a provider");
        assert_eq!(
            places(&provider_problems("provider.yaml", &plain)),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_words_of_a_name_tell_a_key_from_a_keyword() {
        let keys = [
            "api_key",
            "apiKey",
            "X-API-KEY",
            "accessToken",
            "client_secret",
            "Cookie",
            "authorization",
        ];
        assert!(keys.iter().all(|name| is_key_name(name)), "{keys:?}");
        let others = ["keyword", "keywords", "monkeys", "lang", "url"];
        assert!(!others.iter().any(|name| is_key_name(name)), "{others:?}");
    }
}
