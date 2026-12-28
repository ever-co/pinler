// SPDX-License-Identifier: Apache-2.0
//! A research provider that answers from its file. It calls nobody and reads no secret.

use std::borrow::Cow;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_plugin_api::manifest::{Metering, Offer};
use ever_pinler_plugin_api::plugin::not_offered;
use ever_pinler_research_provider_api::{
    KeywordOverview, KeywordOverviewRequest, Plan, ResearchProvider, RunRequest, RunResult,
    ServedRun,
};
use serde_json::{Map, Value};
use url::Url;

use crate::fixture::{CallsFrom, Fixture, Reply, RunError};

/// The provider a fixture file describes.
#[derive(Debug, Clone)]
pub struct FileProvider {
    fixture: Fixture,
}

impl FileProvider {
    /// The provider of this fixture.
    #[must_use]
    pub const fn new(fixture: Fixture) -> Self {
        Self { fixture }
    }

    fn offer(&self, operation: &str) -> Answer<&Offer> {
        let offer = self
            .fixture
            .offers
            .iter()
            .find(|offer| offer.key == operation);
        offer.ok_or_else(|| {
            CallError::permanent("unknown_operation", format!("no offer {operation}"))
        })
    }

    fn counted_by(&self, operation: &str) -> Option<&CallsFrom> {
        let plan = self.fixture.plans.iter().find(|(key, _)| key == operation);
        plan.map(|(_, calls)| calls)
    }
}

/// A whole number, as a script reads `2` and `2.0` alike.
fn whole(value: Option<&Value>) -> Option<u64> {
    let number = value.and_then(Value::as_f64)?;
    let in_range = (0.0..9_007_199_254_740_992.0).contains(&number);
    let is_whole = number.fract() == 0.0 && in_range;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a whole number from 0 to 2 to the 53, so nothing is lost"
    )]
    let count = number as u64;
    is_whole.then_some(count)
}

fn counted(calls: &CallsFrom, input: &Map<String, Value>) -> Answer<Plan> {
    let count =
        whole(input.get(&calls.calls)).filter(|count| (calls.from..=calls.to).contains(count));
    let Some(count) = count else {
        let log = format!(
            "{} holds no count from {} to {}",
            calls.calls, calls.from, calls.to
        );
        return Err(CallError::permanent("invalid_input", log).person(calls.refusal.clone()));
    };
    Ok(Plan::per_call(count))
}

/// The id of the video at an address: the path of a short address, else its `v`.
fn video_id(address: &Value) -> Option<String> {
    let address = address.as_str()?.trim();
    let url = Url::parse(address).ok()?;
    let id = if url.host_str() == Some("youtu.be") {
        url.path().get(1..).unwrap_or_default().to_owned()
    } else {
        let mut pairs = url.query_pairs();
        let found = pairs.find(|(name, _)| name == "v");
        found.map_or_default(|(_, value)| value.into_owned())
    };
    let found = !id.is_empty();
    found.then_some(id)
}

/// What one blank holds, where it can be filled.
fn blank(name: &str, input: &Map<String, Value>) -> Option<Value> {
    if let Some(field) = name.strip_prefix("video-id:") {
        let address = input.get(field).unwrap_or(&Value::Null);
        return video_id(address).map(Value::String);
    }
    let asked = name.strip_prefix("input:")?;
    let (field, default) = match asked.split_once('|') {
        Some((field, default)) => (field, Some(default)),
        None => (asked, None),
    };
    let value = input.get(field).filter(|value| !value.is_null());
    match (value, default) {
        (Some(value), _) => Some(value.clone()),
        (None, Some(default)) => Some(Value::from(default)),
        (None, None) => Some(Value::Null),
    }
}

fn as_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// A text with its blanks filled.
fn filled_text(text: &str, input: &Map<String, Value>) -> Option<Value> {
    let alone = text
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'));
    let one_blank = alone.filter(|name| !name.contains(['{', '}']));
    if let Some(name) = one_blank {
        let value = blank(name, input)?;
        let keeps_its_value = name.starts_with("input:");
        if keeps_its_value {
            return Some(value);
        }
        return Some(Value::from(as_text(&value)));
    }
    let mut written = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let (before, from) = rest.split_at(start);
        written.push_str(before);
        let Some(end) = from.find('}') else {
            break;
        };
        let name = from.get(1..end).unwrap_or_default();
        let value = blank(name, input)?;
        written.push_str(&as_text(&value));
        rest = from.get(end + 1..).unwrap_or_default();
    }
    written.push_str(rest);
    Some(Value::from(written))
}

/// A recorded value with its blanks filled, or nothing when one cannot be.
fn filled(value: &Value, input: &Map<String, Value>) -> Option<Value> {
    match value {
        Value::String(text) => filled_text(text, input),
        Value::Array(items) => {
            let items: Option<Vec<Value>> = items.iter().map(|item| filled(item, input)).collect();
            items.map(Value::Array)
        }
        Value::Object(members) => {
            let mut written = Map::new();
            for (name, member) in members {
                written.insert(name.clone(), filled(member, input)?);
            }
            Some(Value::Object(written))
        }
        other => Some(other.clone()),
    }
}

fn holds(reply: &Reply, input: &Map<String, Value>) -> bool {
    reply
        .when
        .iter()
        .all(|(name, value)| input.get(name) == Some(value))
}

fn failed(error: &RunError) -> CallError {
    let log = error.log.clone();
    let mut failed = match error.kind.as_str() {
        "retry" => CallError::retry("run_failed", log),
        "halt" => CallError::halt("run_failed", log),
        _ => CallError::permanent("run_failed", log),
    };
    failed.code = Cow::Owned(error.code.clone());
    failed
}

fn answered(reply: &Reply, input: &Map<String, Value>) -> Option<Answer<RunResult>> {
    if let Some(error) = &reply.error {
        return Some(Err(failed(error)));
    }
    let recorded = reply.result.as_ref()?;
    let result = filled(recorded, input)?;
    let read = serde_json::from_value(result);
    Some(read.map_err(|error| {
        CallError::permanent("invalid_answer", format!("the file's answer: {error}"))
    }))
}

#[async_trait]
impl ResearchProvider for FileProvider {
    async fn plan(&self, _: &Call, request: RunRequest) -> Answer<Plan> {
        let offer = self.offer(&request.operation)?;
        match offer.metering {
            Metering::Free => Ok(Plan::FREE),
            Metering::PerRun => Ok(Plan::PER_RUN),
            Metering::PerCall => {
                let calls = self.counted_by(&offer.key);
                let calls =
                    calls.ok_or_else(|| CallError::permanent("no_plan", "the file has no plan"))?;
                counted(calls, &request.input)
            }
        }
    }

    async fn run(&self, _: &Call, request: RunRequest) -> Answer<RunResult> {
        let offer = self.offer(&request.operation)?;
        let input = &request.input;
        let replies = self
            .fixture
            .answers
            .iter()
            .filter(|reply| reply.operation == offer.key);
        let mut matching = replies.filter(|reply| holds(reply, input));
        let found = matching.find_map(|reply| answered(reply, input));
        found.unwrap_or_else(|| {
            Err(CallError::permanent(
                "no_answer",
                "the file has no answer for this input",
            ))
        })
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }

    async fn run_served(&self, _: &Call, _: ServedRun) -> Answer<RunResult> {
        Err(not_offered("run-served"))
    }

    async fn keyword_overview(
        &self,
        _: &Call,
        _: KeywordOverviewRequest,
    ) -> Answer<KeywordOverview> {
        Err(not_offered("keyword-overview"))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_video_id_is_read_as_the_old_fixture_read_it() {
        let addresses = [
            ("https://www.youtube.com/watch?v=abc123", Some("abc123")),
            ("  https://youtu.be/xyz789  ", Some("xyz789")),
            ("https://youtu.be/", None),
            ("https://www.youtube.com/watch?v=", None),
            ("https://www.youtube.com/watch?v=a%20b", Some("a b")),
            ("www.youtube.com/watch?v=abc123", None),
            ("salons", None),
        ];
        for (address, id) in addresses {
            let read = video_id(&json!(address));
            assert_eq!(read.as_deref(), id, "{address}");
        }
        assert_eq!(video_id(&json!(5)), None);
    }

    #[test]
    fn a_blank_alone_keeps_its_value_and_a_blank_in_a_text_is_written_as_text() {
        let input = json!({ "samples": 3, "term": "salons" });
        let input = input.as_object().expect("an object");
        assert_eq!(filled(&json!("{input:samples}"), input), Some(json!(3)));
        assert_eq!(
            filled(&json!("{input:order|most relevant}"), input),
            Some(json!("most relevant"))
        );
        assert_eq!(filled(&json!("{input:missing}"), input), Some(Value::Null));
        let text = json!("{input:samples} samples of {input:term}");
        assert_eq!(filled(&text, input), Some(json!("3 samples of salons")));
        assert_eq!(filled(&json!(["{video-id:term}"]), input), None);
        assert_eq!(whole(Some(&json!(2.0))), Some(2));
        assert_eq!(whole(Some(&json!(2.5))), None);
    }
}
