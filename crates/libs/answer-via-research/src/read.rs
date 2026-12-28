// SPDX-License-Identifier: Apache-2.0
//! The answer inside a run that returns answers, as the old providers wrote it: an `answer` observation with the text,
//! or an `answer-availability` one when the surface gave nothing, and a `citation` observation per page it cites.

use ever_pinler_answer_engine_api::{AnswerFormat, EngineAnswer, Link, Searches, SearchesOffer};
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_research_provider_api::{Cost, Observation, Observed, RunResult};
use serde_json::Value;

/// The kind of the observation that holds the text.
const ANSWER: &str = "answer";
/// The kind of the observation that says the surface gave no answer.
const NO_ANSWER: &str = "answer-availability";
/// The kind of the observation of a cited page.
const CITATION: &str = "citation";

fn is_web_address(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    rest.is_some_and(|rest| !rest.is_empty())
}

/// The page a citation names: its address, else a value that is one.
fn link_of(observation: &Observation) -> Option<Link> {
    let from_value = match &observation.value {
        Some(Observed::Text(text)) => Some(text.as_str()),
        _ => None,
    };
    let url = observation.url.as_deref().or(from_value)?;
    let title = observation.label.trim();
    let link = Link {
        url: url.to_owned(),
        title: (!title.is_empty()).then(|| title.to_owned()),
    };
    is_web_address(url).then_some(link)
}

/// The model the supplier says answered, from the details of the answer.
fn model_of(observation: &Observation) -> Option<String> {
    let details = observation.details.as_ref()?;
    let model = details.get("model").and_then(Value::as_str)?.trim();
    (!model.is_empty()).then(|| model.to_owned())
}

/// What a run cost in millionths of a US dollar, when the supplier said so in US dollars.
#[must_use]
pub fn micros_of(cost: &Cost) -> Option<u64> {
    if !cost.currency.eq_ignore_ascii_case("USD") {
        return None;
    }
    let dollars = cost.amount.as_f64().filter(|amount| *amount >= 0.0)?;
    let micros = (dollars * 1_000_000.0).round();
    let fits = micros < 18_446_744_073_709_551_615.0;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a whole number from 0 below the largest u64, so nothing is lost"
    )]
    let whole = micros as u64;
    fits.then_some(whole)
}

/// The answer of a run, exactly as the surface gave it, or a permanent error for the log when the run holds none.
///
/// # Errors
///
/// When the run has neither an answer nor the note that the surface gave none.
pub fn answer_of(
    result: &RunResult,
    searches: SearchesOffer,
    default_place: bool,
) -> Answer<EngineAnswer> {
    let observations = &result.observations;
    let answered = observations.iter().find(|one| one.kind == ANSWER);
    let empty = observations.iter().any(|one| one.kind == NO_ANSWER);
    let text = match answered.and_then(|one| one.value.as_ref()) {
        Some(Observed::Text(text)) => text.clone(),
        Some(Observed::Number(number)) => number.to_string(),
        None if answered.is_some() || empty => String::new(),
        None => {
            let log = "the run holds no answer and does not say the surface gave none";
            return Err(CallError::permanent("no_answer", log));
        }
    };
    let cited = observations.iter().filter(|one| one.kind == CITATION);
    Ok(EngineAnswer {
        text,
        format: AnswerFormat::Markdown,
        links: cited.filter_map(link_of).collect(),
        searches: Searches::none(searches),
        sponsored: Vec::new(),
        products: Vec::new(),
        model_version: answered.and_then(model_of),
        refused: None,
        reported_cost_micros: result.cost.as_ref().and_then(micros_of),
        default_place,
    })
}
