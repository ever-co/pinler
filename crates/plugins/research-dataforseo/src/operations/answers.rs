// SPDX-License-Identifier: Apache-2.0
//! What a model with access to the web answers a buyer's question, and the pages it names.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_research_provider_api::{RunRequest, RunResult};
use ever_pinler_supplier_evidence::values::{number, object, rows, text};
use ever_pinler_supplier_evidence::{
    Block, Counted, Method, Sample, analyze_answer, is_moment, join_annotated, unreported_locale,
};
use ever_pinler_text_rules::characters::trim;
use serde_json::Value;

use crate::wire::Row;

/// The most a model may write when the question names no limit (the supplier's page of its live answers, read on
/// 2026-12-24). An answer never says that it was cut, but one shorter than this was not.
const WRITES_AT_MOST: f64 = 2_048.0;

const NO_ANSWER: &str = "The engine returned no readable answer.";
/// How long `2026-12-08 09:00:00` is.
const WITH_A_SPACE: usize = 19;

/// Reads the answer to the question `asked`.
pub(super) fn findings(request: &RunRequest, asked: &Row, task: &Row) -> Answer<RunResult> {
    let reply = rows(task.get("result")).next();
    let reply = reply.unwrap_or_else(|| object(None));
    let sections = rows(reply.get("items")).flat_map(|item| rows(item.get("sections")));
    let blocks: Vec<Block<'_>> = sections
        .map(|section| Block {
            text: text(section.get("text")),
            notes: section.get("annotations"),
        })
        .collect();
    let joined = join_annotated(&blocks, "\n\n", Counted::Unnamed);
    if trim(&joined.answer).is_empty() {
        return Err(CallError::permanent("no_answer", NO_ANSWER));
    }
    let input = &request.input;
    let observed_at = moment(text(reply.get("datetime")));
    let sample = Sample {
        prompt: text(asked.get("user_prompt")),
        engine: text(input.get("engine")),
        method: Method::ModelApi,
        answer: &joined.answer,
        brand: input.get("brand").and_then(Value::as_str),
        comparison: input.get("comparisonDomains"),
        citations: joined.citations,
        is_incomplete: joined.is_incomplete,
        is_truncated: may_be_cut(reply),
        model: Some(trim(text(reply.get("model_name")))),
        requested_model: Some(text(asked.get("model_name"))),
        search_id: Some(trim(text(task.get("id")))),
        observed_at: observed_at.as_deref(),
        locale: unreported_locale(&request.project),
        ..Sample::default()
    };
    analyze_answer(&request.project.domain, &sample)
}

/// Whether the model wrote as much as it may, so that the end of the answer may be missing.
fn may_be_cut(reply: &Row) -> bool {
    let written = number(reply.get("output_tokens")).and_then(|written| written.as_f64());
    written.is_some_and(|written| written >= WRITES_AT_MOST)
}

/// When the model answered. The supplier writes `2026-12-08 09:00:00 +00:00`; a text that is no time is left out.
fn moment(written: &str) -> Option<String> {
    let written = trim(written);
    let moment = with_a_sign(written).unwrap_or_else(|| written.to_owned());
    is_moment(&moment).then_some(moment)
}

/// The same time with a `T` between the day and the clock, and nothing before the offset.
fn with_a_sign(written: &str) -> Option<String> {
    let (local, offset) = written.rsplit_once(' ')?;
    let (day, clock) = local.split_once(' ')?;
    let is_offset = offset.starts_with(['+', '-']);
    (local.len() >= WITH_A_SPACE && is_offset).then(|| format!("{day}T{clock}{offset}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_of_the_supplier_is_written_as_every_other_time() {
        for (written, expected) in [
            ("2026-12-08 09:00:00 +00:00", "2026-12-08T09:00:00+00:00"),
            (
                " 2026-12-08 09:00:00.25 -05:30\n",
                "2026-12-08T09:00:00.25-05:30",
            ),
            ("2026-12-08T09:00:00Z", "2026-12-08T09:00:00Z"),
        ] {
            assert_eq!(moment(written).as_deref(), Some(expected), "{written}");
        }
        for refused in [
            "",
            "2026-12-08",
            "2026-12-08 09:00:00",
            "2026-12-08 09:00:00 UTC",
            "2026-12-08 09:00 +00:00",
            "2026-02-30 09:00:00 +00:00",
            "yesterday at +00:00",
        ] {
            assert_eq!(moment(refused), None, "{refused}");
        }
    }
}
