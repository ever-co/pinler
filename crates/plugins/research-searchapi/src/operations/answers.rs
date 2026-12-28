// SPDX-License-Identifier: Apache-2.0
//! What an AI answer says to a buyer's question, and which pages it stands on: Google's AI Mode, or one of the
//! assistants people chat with.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::manifest::{Metering, Offer};
use ever_pinler_plugin_api::settings::{Choices, Field};
use ever_pinler_research_provider_api::{
    Observation, Observed, Plan, Project, RunRequest, RunResult,
};
use ever_pinler_supplier_evidence::values::{list, text};
use ever_pinler_supplier_evidence::{
    BlockNames, Details, InputCheck, Method, Sample, Surface, analyze_answer, comparison_field,
    is_blank, is_country, observation, project_locale, project_site_if_any, read_surface,
};
use ever_pinler_text_rules::characters::trim;
use serde_json::Value;

use super::assistants::{Assistant, Chat, Claims, model};
use super::{LONGEST_SEARCH, place};
use crate::redirects::Links;
use crate::search::{Found, Parameters, Supplier, not_finished};

pub(super) const KEY: &str = "answers";

const PROMPT: &str = "Buyer question";
const ENGINE: &str = "Answer surface (defaults to Google AI Mode)";
const AI_MODE: &str = "google_ai_mode";
const ENGINES: [&str; 3] = [AI_MODE, "chatgpt", "gemini"];
const NO_COUNTRY: &str = "Choose a two-letter country for this answer surface.";
const METHOD: &str = "search-surface";
const BLOCKS: BlockNames = BlockNames {
    words: "answer",
    inside: "items",
};

pub(super) fn offer() -> Offer {
    let what = "Observe one answer and its cited pages. Supplier credit usage depends on the engine. Ask consumer surfaces in the intended language.";
    Offer::new(KEY, what)
        .fields(vec![
            Field::text("prompt", PROMPT).required(),
            Field::select("engine", ENGINE, Choices::plain(&ENGINES)),
            Field::text("country", "Two-letter country override").says_optional(),
            Field::text("brand", "Brand name to match").says_optional(),
            comparison_field(),
        ])
        .metering(Metering::PerCall)
}

pub(super) fn plan(request: &RunRequest) -> Answer<Plan> {
    if is_blank(request.input.get("prompt")) {
        let mut check = InputCheck::new(&request.input);
        engine(&mut check);
        check.end()?;
    } else {
        Question::read(request)?;
    }
    Ok(Plan::per_call(1))
}

pub(super) async fn run(supplier: &Supplier, request: &RunRequest) -> Answer<RunResult> {
    let question = Question::read(request)?;
    let found = supplier.search(&question.parameters()).await?;
    let is_failed = question.chat().is_some() && found.has_error();
    if !found.is_finished() || is_failed {
        return Err(not_finished());
    }
    let references = found.get("reference_links");
    let links = match question.chat() {
        Some(_) => Links::untouched(references),
        None => Links::read(supplier, references).await,
    };
    question.read_answer(request, &found, links)
}

/// The surface that is asked. Without a choice it is the AI Mode.
fn engine(check: &mut InputCheck<'_>) -> &'static str {
    match check.value("engine") {
        None => AI_MODE,
        Some(Value::String(chosen)) if chosen.is_empty() => AI_MODE,
        Some(_) => check.choice("engine", ENGINE, &ENGINES),
    }
}

/// Who answers.
enum Asked {
    /// The AI Mode of the search engine, in this market.
    AiMode(String),
    /// An assistant.
    Chat(Chat),
}

struct Question<'a> {
    prompt: &'a str,
    asked: Asked,
    project: &'a Project,
}

/// An answer that was read.
struct Read<'a> {
    found: &'a Found,
    /// The place and the language of the answer.
    locale: Details,
    claims: Option<Claims>,
}

impl<'a> Question<'a> {
    fn read(request: &'a RunRequest) -> Answer<Self> {
        let project = &request.project;
        let mut check = InputCheck::new(&request.input);
        let prompt = check.text("prompt", PROMPT, LONGEST_SEARCH);
        let assistant = match engine(&mut check) {
            "chatgpt" => Some(Assistant::ChatGpt),
            "gemini" => Some(Assistant::Gemini),
            _ => None,
        };
        let country = match check.value("country") {
            None | Some(Value::Null) => None,
            Some(Value::String(chosen)) if chosen.is_empty() => None,
            Some(chosen) => Some(chosen.as_str().map_or("", trim)),
        };
        let needed = assistant.map(|_| trim(&project.market));
        if country.or(needed).is_some_and(|code| !is_country(code)) {
            check.refuse(NO_COUNTRY);
        }
        check.end()?;
        project_site_if_any(&project.domain)?;
        let asked = if let Some(assistant) = assistant {
            Asked::Chat(Chat {
                assistant,
                country: country.or(needed).unwrap_or_default().to_ascii_lowercase(),
            })
        } else {
            let market = country.map(str::to_ascii_uppercase);
            Asked::AiMode(market.unwrap_or_else(|| project.market.clone()))
        };
        Ok(Self {
            prompt,
            asked,
            project,
        })
    }

    const fn chat(&self) -> Option<&Chat> {
        match &self.asked {
            Asked::Chat(chat) => Some(chat),
            Asked::AiMode(_) => None,
        }
    }

    fn engine(&self) -> &'static str {
        self.chat().map_or(AI_MODE, |chat| chat.assistant.engine())
    }

    fn parameters(&self) -> Parameters {
        match &self.asked {
            Asked::Chat(chat) => chat.parameters(self.prompt),
            Asked::AiMode(market) => vec![
                ("engine", AI_MODE.to_owned()),
                ("q", self.prompt.to_owned()),
                ("hl", self.project.language.clone()),
                place(market),
            ],
        }
    }

    fn read_answer(&self, request: &RunRequest, found: &Found, links: Links) -> Answer<RunResult> {
        let blocks = found.get("text_blocks");
        let surface = read_surface(BLOCKS, blocks, links.items.as_ref(), "/text_blocks");
        let locale = match &self.asked {
            Asked::Chat(chat) => {
                chat.check(self.prompt, found)?;
                chat.locale(self.project, found)
            }
            Asked::AiMode(market) => project_locale(Some(market), Some(&self.project.language)),
        };
        let markdown = text(found.get("markdown"));
        let of_chatgpt = |chat: &&Chat| chat.assistant == Assistant::ChatGpt;
        let claims = self.chat().filter(of_chatgpt).and_then(|_| {
            let sources = surface.citations.as_deref();
            Claims::read(found.get("citations"), markdown, sources, &surface.places)
        });
        let read = Read {
            found,
            locale,
            claims,
        };
        // Google's own text is told without the spaces around it, what an assistant wrote exactly as it came.
        let answer = match self.asked {
            _ if trim(markdown).is_empty() => surface.text.clone(),
            Asked::Chat(_) => markdown.to_owned(),
            Asked::AiMode(_) => trim(markdown).to_owned(),
        };
        let mut result = if trim(&answer).is_empty() {
            if list(blocks).is_some_and(|blocks| !blocks.is_empty()) {
                let log = "The answer surface returned blocks without readable answer text.";
                return Err(CallError::permanent("unreadable_answer", log));
            }
            self.no_answer(&read)
        } else {
            self.sampled(request, &answer, surface, &read)?
        };
        if self.chat().is_some() || links.receipt.is_some() {
            result.observations.push(self.receipt(&read, links));
        }
        Ok(result)
    }

    fn sampled(
        &self,
        request: &RunRequest,
        answer: &str,
        surface: Surface,
        read: &Read<'_>,
    ) -> Answer<RunResult> {
        let is_truncated = self
            .chat()
            .is_some_and(|chat| chat.is_truncated(read.found));
        let has_loose_ends = read
            .claims
            .as_ref()
            .is_some_and(|claims| claims.unresolved > 0);
        let sample = Sample {
            prompt: self.prompt,
            engine: self.engine(),
            method: Method::SearchSurface,
            answer,
            brand: request.input.get("brand").and_then(Value::as_str),
            comparison: request.input.get("comparisonDomains"),
            citations: surface.citations,
            passages: surface.passages,
            is_incomplete: surface.is_incomplete || is_truncated || has_loose_ends,
            is_truncated,
            model: self.chat().and_then(|_| model(read.found)),
            search_id: read.found.search_id(),
            observed_at: read.found.observed_at(),
            locale: read.locale.clone(),
            ..Sample::default()
        };
        analyze_answer(&request.project.domain, &sample)
    }

    /// The surface showed no answer to this question, which is worth knowing.
    fn no_answer(&self, read: &Read<'_>) -> RunResult {
        let model = self.chat().and_then(|_| model(read.found));
        let details = Details::new()
            .with("prompt", self.prompt)
            .with("engine", self.engine())
            .with("method", METHOD)
            .and(read.locale.clone())
            .known("model", model)
            .known("modelSource", model.map(|_| "provider"))
            .with("status", "no answer returned")
            .known("supplierSearchId", read.found.search_id())
            .known("observedAt", read.found.observed_at());
        RunResult {
            observations: vec![observation("answer-availability", self.prompt, details)],
            ..RunResult::default()
        }
    }

    /// How many requests the answer took.
    fn receipt(&self, read: &Read<'_>, links: Links) -> Observation {
        let requests = 1 + links.requests;
        let details = Details::new()
            .with("engine", self.engine())
            .with("method", METHOD)
            .known("supplierSearchId", read.found.search_id())
            .known("observedAt", read.found.observed_at())
            .with("supplierRequests", requests)
            .with("searchSubmissions", 1)
            .known("linkResolution", links.receipt);
        let of_chat = self
            .chat()
            .map(|chat| chat.receipt(read.found, read.claims.as_ref()));
        Observation {
            value: Some(Observed::Number(requests.into())),
            ..observation(
                "collection-receipt",
                "Supplier requests",
                details.and(of_chat.unwrap_or_default()),
            )
        }
    }
}
