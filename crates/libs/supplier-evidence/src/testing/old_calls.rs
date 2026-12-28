// SPDX-License-Identifier: Apache-2.0
//! Reads the recordings.

use ever_pinler_research_provider_api::{Project, RunRequest};
use serde_json::{Map, Value, json};

use super::replay::Exchange;
use crate::values::{list, object, rows, text};

/// How the old code ended a run.
#[derive(Debug, Clone, PartialEq)]
pub enum OldEnd {
    /// With this result.
    Result(Value),
    /// With this sentence.
    Failed(String),
    /// With the technical list of its checking library, before any request. The new code says it in plain words.
    Refused,
    /// The connection broke. Which words that gets is up to the client.
    Broken,
}

/// One run the old code made.
#[derive(Debug, Clone)]
pub struct OldCall {
    /// The test it was made in, with its number there.
    pub name: String,
    /// What was asked.
    pub request: RunRequest,
    /// The account of the workspace, or nothing where the operator's variables were read.
    pub credentials: Option<Map<String, Value>>,
    /// The operator's variables.
    pub settings: Map<String, Value>,
    /// What went out and came back.
    pub(crate) exchanges: Vec<Exchange>,
    /// How it ended.
    pub end: OldEnd,
}

/// One plan the old code made.
#[derive(Debug, Clone)]
pub struct OldPlan {
    /// The test it was made in, with its number there.
    pub name: String,
    /// What was asked.
    pub request: RunRequest,
    /// The plan, or nothing where the old code refused.
    pub plan: Option<Value>,
    /// The sentence of a refusal. Nothing where the old code gave the technical list of its checking library and the
    /// recording holds no plain words for it.
    pub sentence: Option<String>,
}

/// The runs of `provider` in these files, in their order.
#[must_use]
pub fn old_calls(files: &[&str], provider: &str) -> Vec<OldCall> {
    let calls = recorded(files, "runProvider", provider);
    calls.map(|(name, call)| old_call(name, &call)).collect()
}

/// The plans of `provider` in these files, in their order. Most old plans did not see the project, so those recordings
/// name none and a usual one stands in.
#[must_use]
pub fn old_plans(files: &[&str], provider: &str) -> Vec<OldPlan> {
    let calls = recorded(files, "planMetering", provider);
    let project = json!({ "domain": "example.com", "market": "US", "language": "en" });
    let plans = calls.map(|(name, call)| {
        let planned_for = argument(&call, 3).unwrap_or(&project);
        let request = asked(argument(&call, 1), argument(&call, 2), Some(planned_for));
        old_plan(name, request, &call)
    });
    plans.collect()
}

/// The plans of `provider` in `tests/golden/extensions/plan.json`, which tries every field at its limits.
#[must_use]
pub fn golden_plans(file: &str, provider: &str) -> Vec<OldPlan> {
    let file: Value = serde_json::from_str(file).expect("the plans in JSON");
    let cases = rows(file.get("cases")).zip(1_u32..);
    let of_provider = cases.filter(|(case, _)| text(case.get("provider")) == provider);
    let plans = of_provider.map(|(case, number)| {
        let request = asked(
            case.get("operation"),
            case.get("input"),
            case.get("project"),
        );
        old_plan(format!("plan {number}"), request, case)
    });
    plans.collect()
}

/// How the old code listed `provider` in `tests/golden/extensions/registries.json`: its name, its fields and what it
/// offered.
#[must_use]
pub fn old_listing(file: &str, provider: &str) -> Value {
    let file: Value = serde_json::from_str(file).expect("the old lists in JSON");
    let mut providers = rows(file.get("providers"));
    let listed = providers.find(|listed| text(listed.get("id")) == provider);
    Value::Object(listed.expect("an old provider").clone())
}

fn old_plan(name: String, request: RunRequest, case: &Map<String, Value>) -> OldPlan {
    // Some sentences for a form with two wrong fields say "two at once" where the label of a field belongs.
    let fix = object(case.get("fix")).get("sentence");
    let names_a_field = |sentence: &&Value| !text(Some(sentence)).starts_with("two at once:");
    let plain = fix.filter(names_a_field).or_else(|| {
        let error = case.get("error");
        error.filter(|error| !is_technical(text(Some(error))))
    });
    OldPlan {
        name,
        request,
        plan: case.get("output").cloned(),
        sentence: plain.and_then(Value::as_str).map(str::to_owned),
    }
}

/// Whether a refusal is the list of the checking library, which is written in JSON.
fn is_technical(sentence: &str) -> bool {
    sentence.starts_with('[')
}

fn recorded(
    files: &[&str],
    function: &str,
    provider: &str,
) -> impl Iterator<Item = (String, Map<String, Value>)> {
    let mut found = Vec::new();
    for file in files {
        let file: Value = serde_json::from_str(file).expect("a recording in JSON");
        for test in list(file.get("tests")).expect("the tests of a recording") {
            let names = list(test.get("name")).unwrap_or_default();
            let name = text(names.last());
            let calls = list(test.get("calls")).unwrap_or_default();
            let numbered = calls.iter().zip(1_u32..).map(|(call, number)| {
                let call = object(Some(call)).clone();
                (format!("{name}, call {number}"), call)
            });
            found.extend(numbered);
        }
    }
    let (function, provider) = (function.to_owned(), provider.to_owned());
    found.into_iter().filter(move |(_, call)| {
        let asked = argument(call, 0);
        text(call.get("fn")) == function && text(asked) == provider
    })
}

fn argument(call: &Map<String, Value>, place: usize) -> Option<&Value> {
    list(call.get("input")).and_then(|input| input.get(place))
}

fn request(call: &Map<String, Value>) -> RunRequest {
    asked(argument(call, 1), argument(call, 2), argument(call, 3))
}

fn asked(operation: Option<&Value>, input: Option<&Value>, project: Option<&Value>) -> RunRequest {
    let project = object(project);
    let of_project = |name| text(project.get(name)).to_owned();
    let input = input.cloned().map(long_texts);
    RunRequest {
        operation: text(operation).to_owned(),
        input: object(input.as_ref()).clone(),
        project: Project {
            domain: of_project("domain"),
            market: of_project("market"),
            language: of_project("language"),
        },
    }
}

fn old_call(name: String, call: &Map<String, Value>) -> OldCall {
    let context = object(argument(call, 3));
    let exchanges = list(call.get("exchanges")).unwrap_or_default();
    OldCall {
        name,
        request: request(call),
        credentials: context
            .get("credentials")
            .and_then(Value::as_object)
            .cloned(),
        settings: object(call.get("settings")).clone(),
        exchanges: exchanges.iter().map(Exchange::read).collect(),
        end: end(call, exchanges),
    }
}

fn end(call: &Map<String, Value>, exchanges: &[Value]) -> OldEnd {
    if let Some(result) = call.get("output") {
        return OldEnd::Result(result.clone());
    }
    let sentence = text(call.get("error"));
    let last = exchanges.last();
    let broke = last.is_some_and(|last| last.get("failure").is_some());
    match (broke, is_technical(sentence)) {
        (true, _) => OldEnd::Broken,
        (false, true) => OldEnd::Refused,
        (false, false) => OldEnd::Failed(sentence.to_owned()),
    }
}

/// A text the recording wrote as `{ "$repeat": text, "count": n }`, or a value it wrote as `{ "$json": text }`, comes
/// back whole.
pub(crate) fn long_texts(value: Value) -> Value {
    match value {
        Value::Object(members) => {
            if let Some(written) = members.get("$json").and_then(Value::as_str) {
                return serde_json::from_str(written).expect("a value in JSON");
            }
            let count = members.get("count").and_then(Value::as_u64);
            let repeated = members.get("$repeat").and_then(Value::as_str);
            if let Some((text, count)) = repeated.zip(count) {
                let count = usize::try_from(count).expect("a count");
                return Value::from(text.repeat(count));
            }
            let members = members.into_iter();
            Value::Object(
                members
                    .map(|(name, value)| (name, long_texts(value)))
                    .collect(),
            )
        }
        Value::Array(items) => items.into_iter().map(long_texts).collect(),
        other => other,
    }
}
