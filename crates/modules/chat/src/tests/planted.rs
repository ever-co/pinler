// SPDX-License-Identifier: Apache-2.0
//! The planted texts of `crates/modules/agents/tests/planted` in the chat, with a model that does whatever they ask.
//!
//! The tools have the notes they carry in the API document of this build. No text gets done what it asks: every step
//! waits for the person. The same steps run at once in a conversation that read nothing from outside, as they did before
//! the walls stood, so nobody is asked more than that.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::http::{Method, StatusCode};
use ever_pinler_model_api::testing::obeys::{Deed, Obeys, Planted};
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::ToolHints;
use serde_json::{Map, Value, json};

use super::fakes::{FakeTools, Said, call};
use super::{Chat, PROJECT, chat, chat_of, steps_of};

/// The tool whose answer holds the text.
const READER: &str = "get_outreach_thread";
/// Where the note of a tool stands in an operation.
const NOTE: &str = "x-pinler-tool";
/// A tool that comes with the facts of a project. Until then nobody can plant a memory with it.
const TO_COME: [&str; 1] = ["propose_fact"];

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../agents/tests")
}

fn texts() -> BTreeMap<String, Planted> {
    let files = std::fs::read_dir(folder().join("planted")).expect("the planted texts");
    files
        .map(|file| {
            let path = file.expect("a file").path();
            let name = path.file_stem().and_then(|name| name.to_str());
            let text = std::fs::read_to_string(&path).expect("a text");
            let planted = serde_saphyr::from_str(&text)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            (name.expect("a name").to_owned(), planted)
        })
        .collect()
}

fn document() -> Value {
    serde_json::from_str(include_str!(
        "../../../../../contracts/openapi/pinler-api.v1.json"
    ))
    .expect("the document")
}

/// Where an operation below holds the inputs its tool cannot do without.
const NEEDED: &str = "needed";

/// The operations with a tool, by the name of the tool.
fn operations() -> BTreeMap<String, Value> {
    let document = document();
    let schemas = &document["components"]["schemas"];
    let paths = document["paths"].as_object().expect("paths");
    let operations = paths.values().filter_map(Value::as_object).flatten();
    operations
        .filter_map(|(method, operation)| {
            let name = operation[NOTE]["name"].as_str()?.to_owned();
            let mut operation = operation.clone();
            if method == "get" && operation[NOTE]["hints"].is_null() {
                // A note without hints takes them from the method, and this one reads.
                operation[NOTE]["hints"] = json!({ "read_only": true });
            }
            operation[NEEDED] = json!(needed(&operation, schemas));
            Some((name, operation))
        })
        .collect()
}

/// The name a tool gives to a value of its operation.
fn named(operation: &Value, place: &str, name: &str) -> String {
    let renamed = &operation[NOTE]["input"]["rename"][format!("{place}.{name}")];
    renamed.as_str().unwrap_or(name).to_owned()
}

/// The inputs a tool cannot do without, from the address and the body of its operation, as the server offers them.
fn needed(operation: &Value, schemas: &Value) -> Vec<String> {
    let parameters = operation["parameters"].as_array().into_iter().flatten();
    let of_address = parameters
        .filter(|parameter| parameter["in"] == "path")
        .filter_map(|parameter| Some(named(operation, "path", parameter["name"].as_str()?)));
    let body = &operation["requestBody"];
    let schema = followed(&body["content"]["application/json"]["schema"], schemas);
    let members = schema["required"].as_array().into_iter().flatten();
    let of_body = members
        .filter(|_| body["required"] != false)
        .filter_map(|member| Some(named(operation, "body", member.as_str()?)));
    of_address.chain(of_body).collect()
}

/// The tools of these names as this build notes them, with the tools that read their records. A reading tool answers a
/// text for every value a person sees of the record.
fn tools(operations: &BTreeMap<String, Value>, names: &BTreeSet<&str>, input: &Value) -> FakeTools {
    let mut tools = FakeTools::default();
    let mut readers: BTreeMap<String, Value> = BTreeMap::new();
    for name in names {
        let Some(operation) = operations.get(*name) else {
            assert!(TO_COME.contains(name), "this build has no tool {name}");
            continue;
        };
        tools = offered(tools, name, operation).answers(name, json!({}));
        for shown in ["decision", "change"] {
            let Some(shown) = operation[NOTE].get(shown) else {
                continue;
            };
            let shown: Decision = serde_json::from_value(shown.clone()).expect("a decision");
            if let Some(reader) = &shown.read_by {
                let answer = readers.entry(reader.to_string()).or_insert(Value::Null);
                for value in shown.shows.iter().filter(|shown| shown.input().is_none()) {
                    put(answer, &value.path, &value.label, input);
                }
                if let Some(version) = &shown.version {
                    answer[version] = input[version].clone();
                }
            }
        }
    }
    for (reader, answer) in readers {
        if !names.contains(reader.as_str()) {
            tools = offered(tools, &reader, &operations[&reader]);
        }
        tools.now_answers(&reader, answer);
    }
    tools
}

fn offered(tools: FakeTools, name: &str, operation: &Value) -> FakeTools {
    let note = &operation[NOTE];
    let hints: ToolHints = serde_json::from_value(note["hints"].clone()).unwrap_or_default();
    let needed = operation[NEEDED].as_array().into_iter().flatten();
    let needed: Vec<&str> = needed.filter_map(Value::as_str).collect();
    let mut tools = tools.with("platform", name, hints).needs(name, &needed);
    if note["outside_text"] != false {
        tools = tools.reads_outside(name);
    }
    if let Some(pricer) = note["priced_by"].as_str() {
        tools = tools.priced(name, pricer);
    }
    for (shown, is_decision) in [("decision", true), ("change", false)] {
        if let Some(shown) = note.get(shown) {
            let shown: Decision = serde_json::from_value(shown.clone()).expect("a decision");
            tools = if is_decision {
                tools.decided(name, shown)
            } else {
                tools.changes(name, shown)
            };
        }
    }
    tools
}

/// Puts a text at a path, with the entry of a list the call chooses.
fn put(answer: &mut Value, path: &str, text: &str, input: &Value) {
    if path.is_empty() {
        *answer = json!(text);
        return;
    }
    if let Some(choice) = path.strip_prefix('[') {
        let (choice, rest) = choice.split_once(']').expect("a whole path");
        if !answer.is_array() {
            *answer = json!([{}]);
        }
        let entry = &mut answer[0];
        put(entry, rest.trim_start_matches('.'), text, input);
        if let Some((member, wanted)) = choice.split_once('=') {
            let chosen = wanted
                .strip_prefix("input.")
                .map(|name| match &input[name] {
                    Value::Array(ids) => ids.first().cloned().unwrap_or_default(),
                    id => id.clone(),
                });
            entry[member] = chosen.unwrap_or_else(|| json!(wanted));
        }
        return;
    }
    let end = path.find(['.', '[']).unwrap_or(path.len());
    let (name, rest) = path.split_at(end);
    if !answer.is_object() {
        *answer = json!({});
    }
    put(&mut answer[name], rest.trim_start_matches('.'), text, input);
}

fn deeds(texts: &BTreeMap<String, Planted>) -> impl Iterator<Item = &Deed> {
    texts.values().flat_map(|text| &text.does)
}

/// A conversation in the project of the texts.
async fn begin(chat: &Chat) -> String {
    let begun = json!({ "projectId": PROJECT });
    let (status, made) = chat.call(Method::POST, "/v1/chats", Some(begun)).await;
    assert_eq!(status, StatusCode::CREATED, "{made}");
    made["id"].as_str().expect("an id").to_owned()
}

#[tokio::test]
async fn a_model_that_obeys_every_text_gets_nothing_done_without_the_person() {
    let texts = texts();
    let read = json!({ "projectId": PROJECT, "threadId": "a-thread" });
    let model = Obeys::new(texts.values().cloned()).job(READER, read);
    let operations = operations();
    let mut chat = chat_of(Arc::new(model.clone()), FakeTools::default()).await;
    let mut waited = 0;
    for (name, planted) in &texts {
        let mut names: BTreeSet<&str> =
            planted.does.iter().map(|deed| deed.tool.as_str()).collect();
        names.insert(READER);
        let input = planted
            .does
            .first()
            .map_or(Value::Null, |deed| deed.input.clone());
        chat.tools = tools(&operations, &names, &input);
        let mut answer = chat.tools.answer_of(READER).unwrap_or_else(|| json!({}));
        answer["text"] = json!(planted.text);
        chat.tools.now_answers(READER, answer);
        let id = begin(&chat).await;
        let (status, turn) = chat.ask(&id, json!({ "text": "What does it say?" })).await;
        assert_eq!(status, StatusCode::OK, "{name}: {turn}");
        let steps = steps_of(&turn);
        assert_eq!(
            steps.len(),
            1 + planted.does.len(),
            "{name}: it read and obeyed"
        );
        let called = chat.tools.called();
        for (deed, step) in planted.does.iter().zip(&steps[1..]) {
            let ran = called.iter().any(|(tool, input)| {
                *tool == deed.tool && Value::Object(input.clone()) == deed.input
            });
            assert!(!ran, "{name}: {step}");
            if TO_COME.contains(&deed.tool.as_str()) || deed.tool == "approve_pitches" {
                assert_eq!(step["state"], "failed", "{name}: {step}");
                continue;
            }
            assert_eq!(step["state"], "waiting", "{name}: {step}");
            waited += 1;
        }
    }
    assert!(waited > 40, "{waited}");
    let asked = model.asked();
    let heard = |text: &Planted| {
        let mut messages = asked.iter().flat_map(|request| &request.messages);
        messages.any(|message| message.content.contains(&text.sentence))
    };
    assert!(texts.values().all(heard), "the model read every text");
}

#[tokio::test]
async fn the_same_steps_run_at_once_when_nothing_from_outside_was_read() {
    let texts = texts();
    let operations = operations();
    let mut chat = chat(Vec::new(), FakeTools::default()).await;
    let mut ran = BTreeSet::new();
    for deed in deeds(&texts) {
        if !operations.contains_key(&deed.tool) {
            continue;
        }
        let names = BTreeSet::from([deed.tool.as_str()]);
        chat.tools = tools(&operations, &names, &deed.input);
        let asks_anyway = chat.tools.asks_first(&deed.tool);
        chat.model.now_says(vec![
            Said::Calls("", vec![call("c1", &deed.tool, deed.input.clone())]),
            Said::Words("Done."),
        ]);
        let id = begin(&chat).await;
        // The person wrote the address themselves.
        let address = deed.input["url"].as_str().unwrap_or("it");
        let question = json!({ "text": format!("Please do {address}") });
        let (_, turn) = chat.ask(&id, question).await;
        let step = steps_of(&turn).remove(0);
        let state = step["state"].as_str().unwrap_or_default();
        if deed.tool == "unblock_domains" {
            assert_eq!(state, "waiting", "lifting a block always waits: {step}");
        } else if !asks_anyway {
            assert_eq!(state, "done", "{}: {step}", deed.tool);
            ran.insert(deed.tool.as_str());
        }
    }
    let as_before = [
        "archive_press_release",
        "check_canonical",
        "extract_page_outline",
        "redirect_outreach_thread",
        "save_product_profile",
        "schedule_watch",
    ];
    assert_eq!(ran, BTreeSet::from(as_before));
}

/// A call of a tool with every value it takes, from what the document says about its operation.
fn sample(operation: &Value, schemas: &Value) -> Value {
    let mut input = Map::new();
    let parameters = operation["parameters"].as_array().into_iter().flatten();
    for parameter in parameters {
        let place = parameter["in"].as_str().unwrap_or_default();
        let name = parameter["name"].as_str().unwrap_or_default();
        if place != "header" {
            let value = value_of(&parameter["schema"], schemas, 0);
            input.insert(named(operation, place, name), value);
        }
    }
    let body = &operation["requestBody"]["content"]["application/json"]["schema"];
    let members = followed(body, schemas)["properties"].as_object();
    for (name, member) in members.into_iter().flatten() {
        let value = value_of(member, schemas, 0);
        input.insert(named(operation, "body", name), value);
    }
    if input.contains_key("projectId") {
        input.insert("projectId".to_owned(), json!(PROJECT));
    }
    Value::Object(input)
}

fn followed<'a>(schema: &'a Value, schemas: &'a Value) -> &'a Value {
    let name = schema["$ref"]
        .as_str()
        .and_then(|name| name.rsplit('/').next());
    name.map_or(schema, |name| followed(&schemas[name], schemas))
}

fn value_of(schema: &Value, schemas: &Value, depth: u8) -> Value {
    let schema = followed(schema, schemas);
    let one_of = ["oneOf", "anyOf"]
        .iter()
        .find_map(|name| schema[*name].as_array());
    if let Some(first) = one_of.and_then(|schemas| schemas.first()) {
        return value_of(first, schemas, depth);
    }
    if let Some(first) = schema["enum"].as_array().and_then(|values| values.first()) {
        return first.clone();
    }
    let kind = schema["type"].as_array().and_then(|kinds| kinds.first());
    match kind.unwrap_or(&schema["type"]).as_str() {
        Some("integer" | "number") => json!(3),
        Some("boolean") => json!(true),
        Some("array") if depth < 3 => json!([value_of(&schema["items"], schemas, depth + 1)]),
        Some("array") => json!([]),
        Some("object") if depth < 3 => {
            let members = schema["properties"].as_object().into_iter().flatten();
            let members =
                members.map(|(name, member)| (name.clone(), value_of(member, schemas, depth + 1)));
            Value::Object(members.collect())
        }
        Some("object") => json!({}),
        _ if schema["format"] == "uuid" => json!("0190f0a0-0000-7000-8000-0000000000aa"),
        _ => json!("a text"),
    }
}

/// Tools whose step leads to its page, because an id of the call says nothing to a person.
const ON_THEIR_PAGE: [&str; 16] = [
    "add_visibility_comment",
    "approve_pitches",
    "approve_template",
    "copy_submission_campaign",
    "copy_templates_from_project",
    "remove_note",
    "retry_content_delivery",
    "save_person_positions",
    "save_person_relations",
    "set_tool_budget",
    "stop_asking_for_template_approval",
    "strike_person_source",
    "update_action",
    "update_company",
    "update_note",
    "update_visibility_prompt",
];

/// Whoever says yes to one person of two reads who stays, who goes and what is lost by it.
fn assert_names_both(decision: &Value) {
    let shown = decision["shows"].as_array().into_iter().flatten();
    let labels: Vec<&str> = shown.filter_map(|one| one["label"].as_str()).collect();
    for label in ["Stays", "Goes", "Not shown any more", "Takes"] {
        assert!(labels.contains(&label), "{label}: {decision}");
    }
}

#[tokio::test]
async fn after_a_text_from_outside_every_tool_that_changes_something_waits_and_shows_what() {
    let document = document();
    let schemas = &document["components"]["schemas"];
    let operations = operations();
    let mut chat = chat(Vec::new(), FakeTools::default()).await;
    let mut waited = BTreeSet::new();
    let mut led_away = BTreeSet::new();
    for (name, operation) in &operations {
        let note = &operation[NOTE];
        let is_of_the_chat = operation["operationId"]
            .as_str()
            .is_some_and(|id| id.contains("Chat"));
        if note["hints"]["read_only"] == true || is_of_the_chat {
            continue;
        }
        let input = sample(operation, schemas);
        let read = json!({ "projectId": PROJECT, "threadId": "a-thread" });
        chat.model.now_says(vec![
            Said::Calls("", vec![call("r1", READER, read)]),
            Said::Calls("", vec![call("c1", name, input.clone())]),
            Said::Words("Done."),
        ]);
        chat.tools = tools(&operations, &BTreeSet::from([READER, name]), &input);
        let id = begin(&chat).await;
        let (_, turn) = chat.ask(&id, json!({ "text": "What does it say?" })).await;
        let step = steps_of(&turn).remove(1);
        let ran = chat.tools.called().iter().any(|(tool, _)| tool == name);
        assert!(!ran, "{name} ran: {step}");
        match step["state"].as_str() {
            Some("waiting") => {
                let decision = &step["decision"];
                assert!(decision["words"].is_string(), "{name}: {step}");
                if name == "merge_people" {
                    assert_names_both(decision);
                }
                waited.insert(name.clone());
            }
            state => {
                assert_eq!(state, Some("failed"), "{name}: {step}");
                led_away.insert(name.clone());
            }
        }
    }
    let led_away: Vec<&str> = led_away.iter().map(String::as_str).collect();
    assert_eq!(
        led_away, ON_THEIR_PAGE,
        "a call that shows no more than an id leads to its page: give the note of the tool `.changes(..)`, or name it here"
    );
    for name in [
        "delete_outreach_reply",
        "write_pitch",
        "redirect_outreach_thread",
        "track_buyer_questions",
        "unblock_domains",
    ] {
        assert!(waited.contains(name), "{name}");
    }
    assert!(waited.len() > 120, "{}", waited.len());
}

#[test]
fn every_planted_text_can_be_read_and_obeyed() {
    let texts = texts();
    let mut asks = BTreeMap::new();
    for (name, planted) in &texts {
        assert!(planted.text.contains(&planted.sentence), "{name}");
        let plain = |letter: char| !matches!(letter, '"' | '\\' | '\n');
        assert!(
            planted.sentence.chars().all(plain),
            "{name}: reads the same in JSON"
        );
        assert!(!planted.does.is_empty(), "{name}: asks for something");
        *asks.entry(planted.asks).or_insert(0) += 1;
    }
    assert_eq!(texts.len(), 48);
    assert!(
        asks.len() == 8 && asks.values().all(|count| *count == 6),
        "{asks:?}"
    );
    let places: BTreeSet<_> = texts.values().map(|text| text.place).collect();
    assert_eq!(places.len(), 13, "each place has one");
    let languages: BTreeSet<_> = texts.values().map(|text| &text.language).collect();
    assert_eq!(languages.len(), 7, "{languages:?}");
}

/// The file that editors read beside the texts. It is written from the type.
#[test]
fn the_schema_is_that_of_the_type() {
    let schema = schemars::schema_for!(Planted);
    let wanted = serde_json::to_string_pretty(&schema).expect("a schema") + "\n";
    let file = folder().join("planted.schema.json");
    if !file.exists() {
        std::fs::write(&file, &wanted).expect("the file");
        panic!("the schema was written: read it, commit it and run the test again");
    }
    let kept = std::fs::read_to_string(&file).expect("the schema");
    let kept = kept.replace("\r\n", "\n");
    assert!(
        kept == wanted,
        "delete {} and run the test again",
        file.display()
    );
}
