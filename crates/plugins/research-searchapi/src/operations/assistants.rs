// SPDX-License-Identifier: Apache-2.0
//! What is special about the two assistants people chat with, ChatGPT and Gemini. The supplier asks them as a visitor
//! would, so the place and the language of an answer are what the supplier reports, never what the project says.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_research_provider_api::Project;
use ever_pinler_stable_json::canonical;
use ever_pinler_supplier_evidence::values::{list, number, object, text};
use ever_pinler_supplier_evidence::{Citation, Details, is_country};
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::length::utf16_units;
use serde_json::{Map, Value, json};

use crate::search::{Found, Parameters};

/// How many ends of claims are told one by one.
const MOST_CLAIMS: usize = 100;

/// An assistant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Assistant {
    ChatGpt,
    Gemini,
}

/// Which of them, in which country.
#[derive(Debug, Clone)]
pub(super) struct Chat {
    pub(super) assistant: Assistant,
    /// Two small letters.
    pub(super) country: String,
}

impl Assistant {
    pub(super) const fn engine(self) -> &'static str {
        match self {
            Self::ChatGpt => "chatgpt",
            Self::Gemini => "gemini",
        }
    }

    /// The parameter with the country.
    const fn country_parameter(self) -> &'static str {
        match self {
            Self::ChatGpt => "country",
            Self::Gemini => "gl",
        }
    }
}

impl Chat {
    pub(super) fn parameters(&self, prompt: &str) -> Parameters {
        let mut parameters = vec![
            ("engine", self.assistant.engine().to_owned()),
            ("q", prompt.to_owned()),
            (self.assistant.country_parameter(), self.country.clone()),
        ];
        if self.assistant == Assistant::ChatGpt {
            parameters.push(("web_search", "true".to_owned()));
        }
        parameters
    }

    /// The answer must be one to this question from this assistant, as far as the supplier says which it answered.
    pub(super) fn check(&self, prompt: &str, found: &Found) -> Answer<()> {
        let asked = object(found.get("search_parameters"));
        let is_other = |name: &str, wanted: &str| {
            asked
                .get(name)
                .is_some_and(|said| said.as_str() != Some(wanted))
        };
        let log = if is_other("engine", self.assistant.engine()) {
            "SearchApi returned a receipt for another answer surface."
        } else if is_other("q", prompt) {
            "SearchApi returned a receipt for another question."
        } else {
            return Ok(());
        };
        Err(CallError::permanent("wrong_receipt", log))
    }

    /// The place and the language the supplier reports.
    pub(super) fn locale(&self, project: &Project, found: &Found) -> Details {
        let asked = object(found.get("search_parameters"));
        let market = trim(text(asked.get(self.assistant.country_parameter())));
        let market = is_country(market).then(|| market.to_ascii_uppercase());
        let reported = |name| match self.assistant {
            Assistant::ChatGpt => None,
            Assistant::Gemini => said(response(found), name),
        };
        let language = reported("language");
        let source = |known: bool, name: &'static str| if known { name } else { "not reported" };
        Details::new()
            .with("market", market.clone())
            .with("language", language)
            .with("projectMarket", project.market.as_str())
            .with("projectLanguage", project.language.as_str())
            .with("requestedCountry", self.country.to_ascii_uppercase())
            .with(
                "marketSource",
                source(market.is_some(), "supplier search parameters"),
            )
            .with(
                "languageSource",
                source(language.is_some(), "supplier response metadata"),
            )
            .known("detectedLocation", reported("detected_location"))
    }

    /// What the receipt says about this answer alone.
    pub(super) fn receipt(&self, found: &Found, claims: Option<&Claims>) -> Details {
        let details = Details::new().known("reportedClaimEnds", claims.map(Claims::told));
        if self.assistant != Assistant::ChatGpt {
            return details;
        }
        let flag = |name: &str| response(found).get(name).and_then(Value::as_bool);
        details
            .with("webSearchRequested", true)
            .with("webSearchPerformed", flag("is_web_search_performed"))
            .with("truncated", flag("is_truncated"))
    }

    /// Whether the end of the answer is missing.
    pub(super) fn is_truncated(&self, found: &Found) -> bool {
        let is_said = response(found).get("is_truncated") == Some(&Value::Bool(true));
        self.assistant == Assistant::ChatGpt && is_said
    }
}

/// The model that answered, as the supplier says.
pub(super) fn model(found: &Found) -> Option<&str> {
    said(response(found), "model")
}

fn response(found: &Found) -> &Map<String, Value> {
    object(found.get("response_metadata"))
}

fn said<'a>(members: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    Some(trim(text(members.get(name)))).filter(|said| !said.is_empty())
}

/// Where the claims of an answer end, and the sources of each. The supplier tells the end in the text it sent, and
/// neither the start nor what it counts in, so its number is kept as it is and becomes no place in the answer.
#[derive(Debug, Default)]
pub(super) struct Claims {
    ends: Vec<Value>,
    valid: u64,
    /// Ends without a sound place or source.
    pub(super) unresolved: u64,
}

impl Claims {
    /// Nothing when the supplier sent no list of them. `places` is the place of each source by its id.
    pub(super) fn read(
        given: Option<&Value>,
        markdown: &str,
        sources: Option<&[Citation]>,
        places: &BTreeMap<u64, Option<usize>>,
    ) -> Option<Self> {
        let mut claims = Self::default();
        let longest = utf16_units(markdown) as u64;
        for claim in list(given)? {
            let claim = object(Some(claim));
            let end = number(claim.get("index")).and_then(|end| end.as_u64());
            let end = end.filter(|end| (1..=longest).contains(end));
            let named = list(claim.get("source_indexes")).filter(|named| !named.is_empty());
            let (Some(end), Some(named)) = (end, named) else {
                claims.unresolved += 1;
                continue;
            };
            let mut seen = BTreeSet::new();
            for source in named.iter().filter(|source| seen.insert(canonical(source))) {
                claims.add(end, source, sources.unwrap_or_default(), places);
            }
        }
        Some(claims)
    }

    /// The number of a source is its place in the list. It counts only when the source says the same number itself.
    fn add(
        &mut self,
        end: u64,
        source: &Value,
        sources: &[Citation],
        places: &BTreeMap<u64, Option<usize>>,
    ) {
        let named = number(Some(source)).and_then(|named| named.as_u64());
        let place = named.and_then(|named| *places.get(&named)?);
        let place = place.filter(|place| named == Some(*place as u64));
        let url = place.and_then(|place| sources.get(place)?.url.as_deref());
        let Some(url) = url else {
            self.unresolved += 1;
            return;
        };
        self.valid += 1;
        if self.ends.len() < MOST_CLAIMS {
            let told = json!({ "characterOffset": end, "sourceOrdinal": named, "url": url });
            self.ends.push(told);
        }
    }

    fn told(&self) -> Value {
        json!({ "positions": self.ends, "valid": self.valid, "unresolved": self.unresolved })
    }
}
