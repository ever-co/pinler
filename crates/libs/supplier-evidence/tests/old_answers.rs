// SPDX-License-Identifier: Apache-2.0
//! The answers and the sources of the old code, read again: the same places, the same passages, the same counts.
#![expect(
    clippy::expect_used,
    reason = "the helpers of a test stop it where it fails"
)]

use ever_pinler_stable_json::canonical;
use ever_pinler_supplier_evidence::testing::{OldEnd, old_calls};
use ever_pinler_supplier_evidence::{
    Block, Citation, Counted, Joined, Method, Sample, SourcePassages, analyze_answer,
    join_annotated, numbered_passages, project_locale,
};
use serde_json::{Map, Value, json};

const CORPUS: &str = include_str!("../../../../tests/golden/extensions/corpus-answers.json");
const RECORDINGS: [&str; 3] = [
    include_str!("../../../../tests/golden/extensions/old-citation-evidence.json"),
    include_str!("../../../../tests/golden/extensions/old-numbered-citations.json"),
    include_str!("../../../../tests/golden/extensions/old-search-surface-evidence.json"),
];

fn text<'a>(case: &'a Value, name: &str) -> &'a str {
    case[name].as_str().unwrap_or_default()
}

fn citations(value: &Value) -> Option<Vec<Citation>> {
    let list = value.as_array()?;
    Some(list.iter().map(Citation::read).collect())
}

fn joined(case: &Value) -> Value {
    let blocks = case["parts"].as_array().expect("the blocks").iter();
    let blocks = blocks.map(|block| Block {
        text: text(block, "text"),
        notes: block.get("annotations"),
    });
    let blocks: Vec<Block<'_>> = blocks.collect();
    let (separator, counted) = match text(case, "supplier") {
        "xai" => ("\n", Counted::Characters),
        _ => ("\n\n", Counted::Unnamed),
    };
    let Joined {
        answer,
        citations,
        is_incomplete,
    } = join_annotated(&blocks, separator, counted);
    let mut written = json!({ "answer": answer, "incomplete": is_incomplete });
    if let Some(citations) = citations {
        let sources = citations.into_iter().map(|one| {
            let members = json!({
                "url": one.url, "title": one.title, "excerpt": one.excerpt, "start": one.start, "end": one.end,
            });
            let members = members.as_object().cloned().unwrap_or_default().into_iter();
            Value::Object(members.filter(|(_, value)| !value.is_null()).collect())
        });
        written["citations"] = sources.collect();
    }
    written
}

fn numbered(case: &Value) -> Value {
    let sources = case["sourceCount"]
        .as_u64()
        .and_then(|count| usize::try_from(count).ok());
    let (passages, is_incomplete) =
        numbered_passages(text(case, "answer"), sources.expect("a count"));
    let passages: Vec<Value> = passages
        .into_iter()
        .map(|(source, of_source)| {
            let kept = json!({
                "attachment": of_source.attachment,
                "count": of_source.count,
                "passages": of_source.passages,
            });
            json!([source, kept])
        })
        .collect();
    json!({ "sourcePassages": passages, "incomplete": is_incomplete })
}

fn analyzed(sample: &Map<String, Value>, method: Method, domain: &str, locale: [&str; 2]) -> Value {
    let given = Value::Object(sample.clone());
    let optional = |name| sample.get(name).and_then(Value::as_str);
    let [market, language] = locale;
    let result = analyze_answer(
        domain,
        &Sample {
            prompt: text(&given, "prompt"),
            engine: text(&given, "engine"),
            method,
            answer: text(&given, "answer"),
            brand: optional("brand"),
            comparison: sample.get("comparisonDomains"),
            citations: match &given["citations"] {
                Value::String(lines) => {
                    let lines = lines.lines().map(str::trim).filter(|line| !line.is_empty());
                    Some(lines.map(Citation::of).collect())
                }
                list => citations(list),
            },
            passages: SourcePassages::new(),
            is_incomplete: false,
            is_truncated: false,
            model: optional("model").map(str::trim),
            requested_model: None,
            search_id: None,
            observed_at: optional("observedAt"),
            locale: project_locale(Some(market), Some(language)),
        },
    );
    json!(result.expect("a result"))
}

#[test]
fn every_answer_of_the_corpus_reads_as_before() {
    let corpus: Value = serde_json::from_str(CORPUS).expect("the corpus");
    let cases = corpus["cases"].as_array().expect("the cases");
    assert_eq!(cases.len(), 28);
    let mut different = Vec::new();
    for case in cases {
        let new = match text(case, "reader") {
            "joinAnnotatedAnswer" => joined(case),
            "numberedSourcePassages" => numbered(case),
            _ => {
                let sample = case["sample"].as_object().expect("a sample");
                analyzed(sample, Method::ModelApi, "shop.example.test", ["US", "en"])
            }
        };
        if canonical(&new) != canonical(&case["output"]) {
            different.push(format!(
                "{}:\n  {}\n  {}",
                text(case, "what"),
                canonical(&new),
                canonical(&case["output"])
            ));
        }
    }
    assert!(different.is_empty(), "{}", different.join("\n"));
}

/// The old import of pasted answers is nothing but this library around its form, so its recordings hold here too.
#[test]
fn every_imported_answer_reads_as_before() {
    let calls = old_calls(&RECORDINGS, "answer-evidence");
    assert_eq!(calls.len(), 12);
    for call in calls {
        let OldEnd::Result(old) = &call.end else {
            continue;
        };
        let project = &call.request.project;
        let locale = [project.market.as_str(), project.language.as_str()];
        let new = analyzed(&call.request.input, Method::Import, &project.domain, locale);
        assert_eq!(canonical(&new), canonical(old), "{}", call.name);
    }
}
