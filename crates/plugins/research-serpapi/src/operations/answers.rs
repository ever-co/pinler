// SPDX-License-Identifier: Apache-2.0
//! What one of Google's AI answers says to a buyer's question, and which pages it stands on.
//!
//! The overview above the results may come in two steps: the first search answers a token in place of the text, and a
//! second search with the token brings the text. So two searches are planned for it, and the second is sent only when
//! there is a token and no text.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::{Metering, Offer};
use ever_pinler_plugin_api::settings::{Choices, Field};
use ever_pinler_research_provider_api::{Observation, Observed, Plan, RunRequest, RunResult};
use ever_pinler_supplier_evidence::values::{is_set, list, object, text};
use ever_pinler_supplier_evidence::{
    BlockNames, Details, InputCheck, Method, Sample, already_paid, analyze_answer,
    comparison_field, found_nothing, observation, project_locale, project_site_if_any,
    read_surface,
};
use serde_json::{Map, Value};

use super::LONGEST_SEARCH;
use super::place::{self, Place};
use crate::search::{Deadline, Parameters, Receipt, completed};

pub(super) const KEY: &str = "answers";

const PROMPT: &str = "Buyer question";
const SURFACE: &str = "Answer surface";
const MODE: &str = "google_ai_mode";
const OVERVIEW: &str = "google_ai_overview";
const SURFACES: [&str; 2] = [MODE, OVERVIEW];
const BLOCKS: BlockNames = BlockNames {
    words: "snippet",
    inside: "list",
};

pub(super) fn offer() -> Offer {
    let what = "Observe a Google AI answer. AI Mode submits one search. AI Overview can submit a second search to retrieve the answer.";
    Offer::new(KEY, what)
        .fields(vec![
            Field::text("prompt", PROMPT).required(),
            Field::select("engine", SURFACE, Choices::plain(&SURFACES)).required(),
            Field::text("brand", "Brand name to match").says_optional(),
            comparison_field(),
            place::field(),
        ])
        .metering(Metering::PerCall)
}

pub(super) fn plan(request: &RunRequest) -> Answer<Plan> {
    let question = Question::read(request)?;
    Ok(Plan::per_call(question.most_searches()))
}

pub(super) async fn run(host: &HostHandle, request: &RunRequest) -> Answer<RunResult> {
    let question = Question::read(request)?;
    let shown = question.ask(host).await?;
    let mut result = question.read_answer(request, &shown)?;
    result.observations.push(question.receipt(&shown.receipts));
    Ok(result)
}

struct Question {
    prompt: String,
    surface: &'static str,
    place: Place,
    language: String,
}

/// What the search engine showed, and the searches that brought it.
struct Shown {
    answer: Map<String, Value>,
    receipts: Vec<Receipt>,
}

impl Question {
    fn read(request: &RunRequest) -> Answer<Self> {
        let mut check = InputCheck::new(&request.input);
        let question = Self {
            surface: check.choice("engine", SURFACE, &SURFACES),
            prompt: check.text("prompt", PROMPT, LONGEST_SEARCH).to_owned(),
            place: Place::read(&mut check, &request.project),
            language: request.project.language.clone(),
        };
        check.end()?;
        project_site_if_any(&request.project.domain)?;
        Ok(question)
    }

    fn is_overview(&self) -> bool {
        self.surface == OVERVIEW
    }

    fn most_searches(&self) -> u64 {
        if self.is_overview() { 2 } else { 1 }
    }

    fn parameters(&self) -> Parameters {
        let engine = if self.is_overview() { "google" } else { MODE };
        vec![
            ("engine", engine.to_owned()),
            ("q", self.prompt.clone()),
            ("hl", self.language.clone()),
            self.place.parameter(),
        ]
    }

    async fn ask(&self, host: &HostHandle) -> Answer<Shown> {
        let deadline = Deadline::from_now();
        let found = completed(host, &self.parameters(), deadline).await?;
        let mut receipts = vec![found.receipt()];
        if !self.is_overview() {
            let answer = found.data;
            return Ok(Shown { answer, receipts });
        }
        let mut answer = object(found.data.get(AI_OVERVIEW)).clone();
        if let Some(token) = token_without_text(&answer) {
            let more = vec![("engine", OVERVIEW.to_owned()), ("page_token", token)];
            let found = completed(host, &more, deadline)
                .await
                .map_err(already_paid)?;
            if found_nothing(&found.data) {
                return Err(unresolved());
            }
            receipts.push(found.receipt());
            answer.clone_from(object(found.data.get(AI_OVERVIEW)));
        }
        Ok(Shown { answer, receipts })
    }

    fn read_answer(&self, request: &RunRequest, shown: &Shown) -> Answer<RunResult> {
        let answer = &shown.answer;
        let blocks = answer.get("text_blocks");
        let path = if self.is_overview() {
            "/ai_overview/text_blocks"
        } else {
            "/text_blocks"
        };
        let surface = read_surface(BLOCKS, blocks, answer.get("references"), path);
        let markdown = text(answer.get("reconstructed_markdown"));
        let body = if is_blank(markdown) {
            surface.text.as_str()
        } else {
            markdown
        };
        let last = shown.receipts.last();
        let search_id = last.and_then(|receipt| receipt.search_id.as_deref());
        let mut latest_first = shown.receipts.iter().rev();
        let observed_at = latest_first.find_map(|receipt| receipt.observed_at.as_deref());
        if is_blank(body) {
            self.check_that_nothing_was_shown(answer)?;
            return Ok(self.no_answer(search_id, observed_at));
        }
        let sample = Sample {
            prompt: &self.prompt,
            engine: self.surface,
            method: Method::SearchSurface,
            answer: body,
            brand: request.input.get("brand").and_then(Value::as_str),
            comparison: request.input.get("comparisonDomains"),
            citations: surface.citations,
            passages: surface.passages,
            is_incomplete: surface.is_incomplete,
            search_id,
            observed_at,
            locale: project_locale(Some(&self.place.market), Some(&self.language)),
            ..Sample::default()
        };
        analyze_answer(&request.project.domain, &sample)
    }

    /// An answer that is there and cannot be read is a failure, not a finding.
    fn check_that_nothing_was_shown(&self, answer: &Map<String, Value>) -> Answer<()> {
        let has_blocks = list(answer.get("text_blocks")).is_some_and(|blocks| !blocks.is_empty());
        if has_blocks {
            let log = "The answer surface returned blocks without readable answer text.";
            return Err(CallError::permanent("unreadable_answer", log));
        }
        if self.is_overview() && is_set(answer.get("page_token")) {
            return Err(unresolved());
        }
        Ok(())
    }

    /// The search engine showed no answer to this question, which is worth knowing.
    fn no_answer(&self, search_id: Option<&str>, observed_at: Option<&str>) -> RunResult {
        let details = Details::new()
            .with("engine", self.surface)
            .with("method", "search-surface")
            .with("status", "no answer returned")
            .with("prompt", self.prompt.as_str())
            .with("market", self.place.market.as_str())
            .with("language", self.language.as_str())
            .known("observedAt", observed_at)
            .known("supplierSearchId", search_id);
        RunResult {
            observations: vec![observation(
                "answer-availability",
                self.prompt.as_str(),
                details,
            )],
            ..RunResult::default()
        }
    }

    /// How many requests the answer took.
    fn receipt(&self, receipts: &[Receipt]) -> Observation {
        let searches = receipts.len() as u64;
        let archive_reads: u64 = receipts.iter().map(|receipt| receipt.archive_reads).sum();
        let each = receipts
            .iter()
            .map(|receipt| Value::Object(receipt.details().into()));
        let details = Details::new()
            .with("engine", self.surface)
            .with("market", self.place.market.as_str())
            .with("language", self.language.as_str())
            .with("receipts", each.collect::<Vec<Value>>())
            .with("plannedCalls", self.most_searches())
            .with("attemptedCalls", searches)
            .with("searchSubmissions", searches)
            .with("archiveReads", archive_reads);
        Observation {
            value: Some(Observed::Number((searches + archive_reads).into())),
            ..observation("collection-receipt", "Supplier requests", details)
        }
    }
}

/// The member of the first and of the second answer that holds the overview.
const AI_OVERVIEW: &str = "ai_overview";

/// The failure of an overview the first search announced and the second one did not bring.
fn unresolved() -> CallError {
    let log = "The supplier returned an unresolved Overview continuation.";
    CallError::permanent("unreadable_answer", log)
}

/// The token for the text of an overview that came without one.
fn token_without_text(overview: &Map<String, Value>) -> Option<String> {
    let token = text(overview.get("page_token")).trim();
    let has_blocks = list(overview.get("text_blocks")).is_some_and(|blocks| !blocks.is_empty());
    let has_text = has_blocks || !is_blank(text(overview.get("reconstructed_markdown")));
    (!token.is_empty() && !has_text).then(|| token.to_owned())
}

fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}
