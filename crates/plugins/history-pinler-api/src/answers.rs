// SPDX-License-Identifier: Apache-2.0
//! The answers a run of the live app holds, in the form of the contract.
//!
//! A run keeps each answer as an observation of kind `answer`: the question as its label, the text as its value, and
//! the engine, the way it was asked, the model and the market in its details. The citations of an answer follow it as
//! observations of kind `citation`, up to the next answer. Other observations, such as mentions, are read again by the
//! module itself and are left out.

use ever_pinler_answer_engine_api::{
    AnswerFormat, EngineAnswer, EngineKind, Link, Market, SearchesOffer,
};
use ever_pinler_answer_history_api::StoredAnswer;
use serde_json::{Map, Value};
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

use crate::wire::{Observation, Run};

/// A detail of an observation as text, when it has one.
fn detail<'a>(details: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    let value = details.get(name)?.as_str()?.trim();
    (!value.is_empty()).then_some(value)
}

/// The kind of engine from the way it was asked: through a supplier as a buyer sees it, or through a model's API.
fn kind_of(details: &Map<String, Value>) -> EngineKind {
    match detail(details, "method") {
        Some("model-api") => EngineKind::Model,
        _ => EngineKind::App,
    }
}

/// What a kind of engine says of its searches when the run kept none.
fn searches_of(kind: EngineKind) -> SearchesOffer {
    match kind {
        EngineKind::Model => SearchesOffer::NotOffered,
        EngineKind::App | EngineKind::ModelSearch => SearchesOffer::Hidden,
    }
}

/// The market the answer was asked in, else the market of the project it was asked for.
fn market_of(details: &Map<String, Value>) -> Option<Market> {
    let country = detail(details, "market").or_else(|| detail(details, "projectMarket"))?;
    let language = detail(details, "language").or_else(|| detail(details, "projectLanguage"))?;
    Some(Market::new(country, language))
}

/// When the answer came: when it was observed, else when the run ended, never before it was asked.
fn received_at(details: &Map<String, Value>, run: &Run) -> OffsetDateTime {
    let observed = detail(details, "observedAt")
        .and_then(|text| OffsetDateTime::parse(text, &Rfc3339).ok())
        .or(run.completed_at)
        .unwrap_or(run.created_at);
    observed.max(run.created_at)
}

/// The id of the `number`th answer of a run: the run id first, so the answers of a run keep their order.
pub(crate) fn source_id(run: &str, number: usize) -> String {
    format!("{run}:{number:04}")
}

/// One answer and the citations that follow it.
fn stored(
    run: &Run,
    number: usize,
    said: &Observation,
    cited: &[&Observation],
) -> Option<StoredAnswer> {
    let details = &said.details;
    let prompt = said
        .label
        .as_deref()
        .or_else(|| detail(details, "prompt"))?
        .trim();
    let text = said.value.as_str()?;
    let engine = detail(details, "engine")?;
    if prompt.is_empty() {
        return None;
    }
    let kind = kind_of(details);
    let mut answer = EngineAnswer::plain(text, searches_of(kind));
    answer.format = AnswerFormat::Markdown;
    answer.model_version = detail(details, "model").map(str::to_owned);
    answer.links = cited
        .iter()
        .filter_map(|one| {
            let url = one.url.as_deref()?.trim();
            let title = one
                .label
                .as_deref()
                .map(str::trim)
                .filter(|title| !title.is_empty());
            (!url.is_empty()).then(|| Link {
                url: url.to_owned(),
                title: title.map(str::to_owned),
            })
        })
        .collect();
    Some(StoredAnswer {
        source_id: source_id(&run.id, number),
        engine: engine.to_owned(),
        kind,
        prompt: prompt.to_owned(),
        market: market_of(details)?,
        asked_at: run.created_at,
        received_at: received_at(details, run),
        answer,
    })
}

/// The answers of a finished run, in their order. A run that failed or holds no answer gives none.
pub(crate) fn answers_of(run: &Run) -> Vec<StoredAnswer> {
    if run.status != "completed" {
        return Vec::new();
    }
    let starts: Vec<usize> = (0..run.observations.len())
        .filter(|place| run.observations[*place].kind == "answer")
        .collect();
    let mut answers = Vec::new();
    for (number, start) in starts.iter().enumerate() {
        let end = starts
            .get(number + 1)
            .copied()
            .unwrap_or(run.observations.len());
        let cited: Vec<&Observation> = run.observations[start + 1..end]
            .iter()
            .filter(|one| one.kind == "citation")
            .collect();
        if let Some(answer) = stored(run, number, &run.observations[*start], &cited) {
            answers.push(answer);
        }
    }
    answers
}

/// How long a run may still be asked before it counts as stuck and is passed over.
const STILL_ASKED: Duration = Duration::days(1);

/// Whether a run may still bring answers: queued or running, and younger than a day.
pub(crate) fn unfinished(run: &Run, now: OffsetDateTime) -> bool {
    let asked = matches!(run.status.as_str(), "queued" | "running");
    asked && now - run.created_at < STILL_ASKED
}
