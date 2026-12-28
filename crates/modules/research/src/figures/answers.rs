// SPDX-License-Identifier: Apache-2.0
//! The answers a run captured, one row each, with what the figures count by.
//!
//! An answer is a finding with a text, or a check that says the surface gave none. What a supplier did not report stays
//! unknown and is never a no: an answer without a mention finding is not an answer that leaves the brand out. The same
//! capture read again by another run is matched by its receipt, so it counts once, at its first reading.

use ever_pinler_stable_json::sha256;
use serde::Serialize;
use serde_json::{Value, json};
use time::OffsetDateTime;

use super::questions::{self, Sources};
use super::written::{DATAFORSEO, captured, filled, is_same, is_text, text_of, trimmed, whole};
use crate::tables::run;

/// What a check says when the surface gave no answer.
const NO_ANSWER: &str = "no answer returned";
/// The method of a model asked directly.
const MODEL: &str = "model-api";
/// These collectors copied the model they asked for into the finding when the supplier named none.
const ASKED_MODEL: [&str; 3] = [DATAFORSEO, "grok-search", "brave-answers"];
/// These collectors copied the market and language of the project into the finding without sending them.
const ASKED_PLACE: [&str; 4] = [DATAFORSEO, "exa-answer", "you-research", "grok-search"];
/// Words that stand for no value.
const UNSTATED: [&str; 9] = [
    "unknown",
    "unspecified",
    "unavailable",
    "not supplied",
    "not reported",
    "n/a",
    "auto",
    "default",
    "",
];
/// What a finding shares with the answer it belongs to.
const SHARED: [&str; 7] = [
    "prompt",
    "engine",
    "method",
    "model",
    "market",
    "language",
    "observedAt",
];

/// An answer of a run, or a check that recorded none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Answer {
    /// Its place among the findings of the run.
    pub(crate) position: i32,
    /// Whether there was an answer. False is a check that says there was none.
    pub(crate) returned: bool,
    pub(crate) asked: Asked,
    /// When the supplier says it was captured.
    pub(crate) captured_at: Option<OffsetDateTime>,
    /// The same for every reading of one capture.
    pub(crate) capture_key: String,
    /// Whether it names the brand, when that was measured.
    pub(crate) mentioned: Option<bool>,
    /// Whether it cites the site, when that was measured.
    pub(crate) cited: Option<bool>,
    /// The hosts of its links, one for each link.
    pub(crate) hosts: Vec<String>,
    /// The places of its links among the findings of the run.
    pub(crate) links: Vec<usize>,
    /// The question it answers and what it says of its sources. Nothing for an answer that names no question.
    pub(crate) question: Option<Question>,
}

/// The question of an answer. The answers to one question are told apart by more than by what was asked: also by an
/// engine whose name says nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Question {
    /// The engine as the supplier wrote it, without the spaces around it.
    pub(crate) engine: Option<String>,
    /// The same for every reading of one capture of an answer to it.
    pub(crate) key: String,
    pub(crate) sources: Sources,
}

/// What was asked and where, in the words of the supplier. Nothing where it stated none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Asked {
    pub(crate) prompt: Option<String>,
    pub(crate) engine: Option<String>,
    pub(crate) method: Option<String>,
    pub(crate) model: Option<String>,
    pub(crate) market: Option<String>,
    pub(crate) language: Option<String>,
}

/// A finding that holds an answer, before it is compared with the others.
struct Anchor<'a> {
    position: usize,
    returned: bool,
    details: &'a Value,
    asked: Asked,
    /// The engine as written, without the spaces around it.
    engine: Option<String>,
}

fn detail<'a>(finding: &'a Value, name: &str) -> Option<&'a Value> {
    finding.get("details")?.get(name)
}

/// What a finding says about its context, or nothing when it says it does not know.
fn stated(details: &Value, name: &str) -> Option<String> {
    let text = details.get(name)?.as_str()?;
    let plain = trimmed(text).to_lowercase();
    (!UNSTATED.contains(&plain.as_str())).then(|| text.to_owned())
}

impl Asked {
    fn of(run: &run::Model, finding: &Value, details: &Value) -> Self {
        let of_model = text_of(details.get("method")).as_deref() == Some(MODEL);
        let provider = run.provider_id.as_str();
        let place = |name: &str| {
            let was_sent = details.get(format!("{name}Source")).is_some();
            let is_copied = of_model && ASKED_PLACE.contains(&provider) && !was_sent;
            if is_copied {
                return None;
            }
            stated(details, name)
        };
        Self {
            prompt: prompt_of(run, finding, details),
            engine: stated(details, "engine"),
            method: stated(details, "method"),
            model: model_of(run, details, of_model),
            market: place("market"),
            language: place("language"),
        }
    }
}

/// The question: the one the finding names, or its label when that is what the run asked.
fn prompt_of(run: &run::Model, finding: &Value, details: &Value) -> Option<String> {
    if let Some(prompt) = filled(details.get("prompt")) {
        return Some(prompt.to_owned());
    }
    let label = text_of(finding.get("label")).filter(|label| !trimmed(label).is_empty())?;
    let was_asked = |name: &str| text_of(run.input.get(name)).as_deref() == Some(&*label);
    (was_asked("query") || was_asked("prompt")).then(|| label.into_owned())
}

/// The model that answered. The one that was asked for names it only when the supplier says so, or named another.
fn model_of(run: &run::Model, details: &Value, of_model: bool) -> Option<String> {
    let provider = run.provider_id.as_str();
    let is_reported = text_of(details.get("modelSource")).as_deref() == Some("provider");
    let is_copied = of_model && ASKED_MODEL.contains(&provider) && !is_reported;
    if !is_copied {
        return stated(details, "model");
    }
    let asked = run.input.get("model").and_then(Value::as_str)?;
    let answered = text_of(details.get("model"))?;
    let is_another = provider == DATAFORSEO && answered != asked;
    is_another.then(|| stated(details, "model")).flatten()
}

/// Whether a finding holds an answer, and which.
fn is_answer(finding: &Value) -> Option<bool> {
    let kind = finding.get("kind")?.as_str()?;
    match kind {
        "answer" => filled(finding.get("value")).map(|_| true),
        "answer-availability" => is_text(detail(finding, "status"), NO_ANSWER).then_some(false),
        _ => None,
    }
}

/// The answers of a run for a project on this domain, in the order it found them.
pub(crate) fn answers_of(run: &run::Model, domain: &str) -> Vec<Answer> {
    let findings = run.observations.as_array().map_or(&[][..], Vec::as_slice);
    let anchors: Vec<Anchor<'_>> = findings
        .iter()
        .enumerate()
        .filter_map(|(position, finding)| {
            let details = finding.get("details").unwrap_or(&Value::Null);
            Some(Anchor {
                position,
                returned: is_answer(finding)?,
                details,
                asked: Asked::of(run, finding, details),
                engine: engine_of(details),
            })
        })
        .collect();
    let answers = anchors.iter().enumerate().map(|(index, anchor)| Answer {
        question: question(run, findings, domain, &anchors, index),
        ..answer(run, findings, &anchors, index, anchor)
    });
    answers.collect()
}

fn engine_of(details: &Value) -> Option<String> {
    let written = text_of(details.get("engine"))?;
    let engine = trimmed(&written);
    (!engine.is_empty()).then(|| engine.to_owned())
}

/// The question of one of the answers of a run, with what the run says of its sources.
fn question(
    run: &run::Model,
    findings: &[Value],
    domain: &str,
    anchors: &[Anchor<'_>],
    index: usize,
) -> Option<Question> {
    let anchor = &anchors[index];
    let prompt = anchor.asked.prompt.as_ref()?;
    let alike = |other: &&Anchor<'_>| {
        other.asked.prompt.as_ref() == Some(prompt) && other.engine == anchor.engine
    };
    let earlier = anchors[..index].iter().filter(alike).count();
    let sample = sample_of(run, findings, anchor.details, anchors.len());
    let key = json!([
        run.provider_id,
        run.series,
        sample,
        prompt,
        anchor.engine,
        earlier
    ]);
    let asked = questions::Asked {
        details: anchor.details,
        returned: anchor.returned,
        of: anchors.len(),
    };
    Some(Question {
        engine: anchor.engine.clone(),
        key: sha256(&key),
        sources: questions::sources_of(findings, domain, asked),
    })
}

fn answer(
    run: &run::Model,
    findings: &[Value],
    anchors: &[Anchor<'_>],
    index: usize,
    anchor: &Anchor<'_>,
) -> Answer {
    let details = anchor.details;
    let alike = |other: &&Anchor<'_>| other.asked == anchor.asked;
    let earlier = anchors[..index].iter().filter(alike).count();
    let sample = sample_of(run, findings, details, anchors.len());
    let asked = &anchor.asked;
    let key = json!([run.provider_id, run.series, asked, sample, earlier]);
    let observed = text_of(details.get("observedAt"));
    let rivals = anchors
        .iter()
        .filter(alike)
        .filter(|other| other.returned && text_of(other.details.get("observedAt")) == observed);
    // A finding that could belong to two answers is evidence of neither.
    let is_alone = anchor.returned && rivals.count() == 1;
    let own = if is_alone { findings } else { &[] };
    let own = own.iter().enumerate();
    let own = own.filter(|(_, finding)| belongs(finding, details));
    let is_link = |finding: &Value| is_text(finding.get("kind"), "citation");
    let links = own.clone().filter(|(_, finding)| is_link(finding));
    let links = links.map(|(place, _)| place).collect();
    let own = own.map(|(_, finding)| finding);
    Answer {
        position: i32::try_from(anchor.position).unwrap_or(i32::MAX),
        returned: anchor.returned,
        asked: asked.clone(),
        captured_at: observed.and_then(|written| captured(&run.provider_id, &written)),
        capture_key: sha256(&key),
        mentioned: any(own.clone().filter_map(mention)),
        cited: any(own.clone().filter_map(citation)),
        hosts: own.filter_map(host).collect(),
        links,
        question: None,
    }
}

/// Whether a finding was made in the context of an answer.
pub(super) fn belongs(finding: &Value, details: &Value) -> bool {
    let same = |name: &&str| is_same(detail(finding, name), details.get(name));
    SHARED.iter().all(same)
}

/// Whether one of these holds. Nothing when there are none.
fn any(found: impl Iterator<Item = bool>) -> Option<bool> {
    found.reduce(|one, other| one || other)
}

fn mention(finding: &Value) -> Option<bool> {
    let is_mention = is_text(finding.get("kind"), "mention");
    match whole(finding.get("value")).filter(|_| is_mention)? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// Whether the site was cited. None cited counts only when the supplier gave its whole list of sources.
fn citation(finding: &Value) -> Option<bool> {
    let is_count = is_text(finding.get("kind"), "cited-pages");
    let count = finding.get("value").filter(|_| is_count)?.as_f64()?;
    let coverage = text_of(detail(finding, "coverage"));
    let is_whole = coverage.is_none_or(|coverage| coverage == "supplied");
    let is_known = count > 0.0 || (count == 0.0 && is_whole);
    is_known.then_some(count > 0.0)
}

/// The host of a link, port included, in lower case: everything between `//` and the next `/`, `?` or `#`.
fn host(finding: &Value) -> Option<String> {
    if !is_text(finding.get("kind"), "citation") {
        return None;
    }
    let address = text_of(finding.get("url"))?.to_lowercase();
    let rest = address
        .strip_prefix("http://")
        .or_else(|| address.strip_prefix("https://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    (!host.is_empty()).then(|| host.to_owned())
}

/// What the readings of one capture share: the receipt of the supplier, or the content of a saved capture. A capture
/// with neither belongs to its run alone.
fn sample_of(run: &run::Model, findings: &[Value], details: &Value, answers: usize) -> String {
    if text_of(details.get("method")).as_deref() == Some("import") {
        return format!("import:{}", sha256(&run.input));
    }
    let receipt = match details.get("supplierSearchId") {
        Some(Value::String(receipt)) => Some(receipt.as_str()),
        _ if run.provider_id == "serpapi" && answers == 1 => last_receipt(findings),
        _ => None,
    };
    match receipt.map(trimmed).filter(|receipt| !receipt.is_empty()) {
        Some(receipt) => format!("receipt:{receipt}"),
        None => format!("run:{}", run.id),
    }
}

/// The last receipt of the one list of receipts of a run.
fn last_receipt(findings: &[Value]) -> Option<&str> {
    let is_list = |finding: &&Value| is_text(finding.get("kind"), "collection-receipt");
    let mut lists = findings.iter().filter(is_list);
    let list = lists.next().filter(|_| lists.next().is_none())?;
    let receipts = detail(list, "receipts")?.as_array()?;
    receipts.last()?.get("searchId")?.as_str()
}
