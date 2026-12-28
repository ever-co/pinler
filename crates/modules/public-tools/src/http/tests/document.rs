// SPDX-License-Identifier: Apache-2.0
//! The document describes the answers of the libraries: every recorded answer has the members it names and no other.

use ever_pinler_module_api::Module as _;
use serde_json::Value;

use crate::PublicToolsModule;

/// Compares a value with a schema of the document.
struct Reader<'a> {
    components: &'a Value,
    problems: Vec<String>,
}

impl Reader<'_> {
    fn read(&mut self, value: &Value, schema: &Value, place: &str) {
        if let Some(name) = schema["$ref"].as_str() {
            let name = name.rsplit('/').next().unwrap_or_default();
            let schema = self.components[name].clone();
            assert!(schema.is_object(), "{name} is not in the document");
            return self.read(value, &schema, place);
        }
        if let Some(either) = schema["oneOf"].as_array() {
            let of_null = |one: &&Value| one["type"] == "null";
            if value.is_null() && either.iter().any(|one| of_null(&one)) {
                return;
            }
            let other = either.iter().find(|one| !of_null(one));
            return self.read(value, other.expect("a form"), place);
        }
        if let Some(values) = schema["enum"].as_array() {
            if !values.contains(value) {
                self.problems.push(format!("{place} is {value}"));
            }
            return;
        }
        let kinds = &schema["type"];
        let kinds = kinds.as_array().cloned().unwrap_or(vec![kinds.clone()]);
        if !kinds.iter().any(|kind| is_a(value, kind)) {
            self.problems.push(format!("{place} is no {kinds:?}"));
            return;
        }
        match value {
            Value::Array(items) => {
                for item in items {
                    self.read(item, &schema["items"], &format!("{place}[]"));
                }
            }
            Value::Object(members) => {
                for (name, member) in members {
                    let known = &schema["properties"][name];
                    let place = format!("{place}.{name}");
                    match known {
                        Value::Null if schema["additionalProperties"] == true => {}
                        Value::Null => self.problems.push(format!("{place} is not named")),
                        known => self.read(member, known, &place),
                    }
                }
                let required = schema["required"].as_array();
                for name in required.into_iter().flatten().filter_map(Value::as_str) {
                    if !members.contains_key(name) {
                        self.problems.push(format!("{place}.{name} is missing"));
                    }
                }
            }
            _ => {}
        }
    }
}

fn is_a(value: &Value, kind: &Value) -> bool {
    match kind.as_str().unwrap_or_default() {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "integer" => value.is_u64(),
        "number" => value.is_number(),
        "string" => value.is_string(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        _ => false,
    }
}

/// The recorded answers that are written in full.
fn answers(cases: &str) -> Vec<Value> {
    let cases: Value = serde_json::from_str(cases).expect("cases");
    let cases = cases["cases"].as_array().expect("cases").iter();
    let answers = cases.map(|case| case["output"].clone());
    let whole =
        answers.filter(|answer| answer.is_object() && !answer.to_string().contains("\"sha256\""));
    whole.collect()
}

#[test]
fn every_recorded_answer_is_as_the_document_says() {
    macro_rules! recorded {
        ($name:literal) => {
            answers(include_str!(concat!(
                "../../../../../../tests/golden/public-tools/",
                $name,
                ".json"
            )))
        };
    }
    let (_, document, _) = PublicToolsModule::default().router().into_parts();
    let document = serde_json::to_value(&document).expect("a document");
    let of_titles = |answer: &Value| answer["keyword"].is_string();
    let (titles, descriptions) = recorded!("writing").into_iter().partition(of_titles);
    let recorded = [
        ("PageOutline", recorded!("pages-outline")),
        ("SitemapUrls", recorded!("pages-sitemaps")),
        ("CanonicalReport", recorded!("pages-canonical")),
        ("BrokenLinksReport", recorded!("pages-broken-links")),
        ("RobotsTxtReport", recorded!("pages-robots-site")),
        ("StructuredData", recorded!("schema-article")),
        ("StructuredData", recorded!("schema-faq")),
        ("StructuredData", recorded!("schema-qa")),
        ("Readability", recorded!("readability-texts")),
        ("TitleIdeas", titles),
        ("DescriptionIdeas", descriptions),
    ];
    for (name, answers) in recorded {
        assert!(!answers.is_empty(), "{name}");
        let mut reader = Reader {
            components: &document["components"]["schemas"],
            problems: Vec::new(),
        };
        let schema = &document["components"]["schemas"][name];
        for answer in answers {
            reader.read(&answer, schema, name);
        }
        assert_eq!(reader.problems, Vec::<String>::new());
    }
}
