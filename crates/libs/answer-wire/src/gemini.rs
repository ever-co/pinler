// SPDX-License-Identifier: Apache-2.0
//! The content-generation interface: a system instruction and contents in, candidates out. A search grounds the answer
//! and says its queries and the pages it used.

use ever_pinler_answer_engine_api::{
    AnswerFormat, EngineAnswer, Link, Market, Searches, SearchesOffer,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::chat::note;
use crate::preset::{PresetRoute, Search};
use crate::read::{is_web, unreadable};

/// Why a candidate stopped when it was blocked.
const BLOCKED: &[&str] = &["SAFETY", "PROHIBITED_CONTENT", "BLOCKLIST", "SPII"];

/// The path of a route of this interface, after its address.
pub(crate) fn path(route: &PresetRoute) -> String {
    format!("models/{}:generateContent", route.model)
}

/// The body of a question to a route.
#[must_use]
pub(crate) fn body(route: &PresetRoute, prompt: &str, market: &Market) -> Value {
    let mut body = json!({
        "systemInstruction": { "parts": [{ "text": note(market) }] },
        "contents": [{ "role": "user", "parts": [{ "text": prompt }] }],
    });
    if route.search == Search::GoogleSearch {
        body["tools"] = json!([{ "googleSearch": {} }]);
    }
    body
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Wire {
    #[serde(default)]
    candidates: Vec<Candidate>,
    #[serde(default)]
    model_version: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Candidate {
    #[serde(default)]
    content: Option<Content>,
    #[serde(default)]
    finish_reason: Option<String>,
    #[serde(default)]
    grounding_metadata: Option<Grounding>,
}

#[derive(Debug, Deserialize)]
struct Content {
    #[serde(default)]
    parts: Vec<Part>,
}

#[derive(Debug, Deserialize)]
struct Part {
    #[serde(default)]
    text: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Grounding {
    #[serde(default)]
    web_search_queries: Vec<String>,
    #[serde(default)]
    grounding_chunks: Vec<Chunk>,
}

#[derive(Debug, Deserialize)]
struct Chunk {
    #[serde(default)]
    web: Option<Page>,
}

#[derive(Debug, Deserialize)]
struct Page {
    #[serde(default)]
    uri: Option<String>,
    #[serde(default)]
    title: Option<String>,
}

/// The answer in a reply, as the supplier gave it: the text of the first candidate, the pages that ground it, and the
/// queries of its searches where the route shows them.
///
/// # Errors
///
/// A reply that is no answer, for the log.
pub(crate) fn read_reply(body: &[u8], searches: SearchesOffer) -> Result<EngineAnswer, String> {
    let wire: Wire = serde_json::from_slice(body).map_err(|error| unreadable(&error))?;
    let candidate = wire
        .candidates
        .first()
        .ok_or("the answer has no candidate")?;
    let parts = candidate
        .content
        .iter()
        .flat_map(|content| content.parts.iter());
    let text: String = parts.filter_map(|part| part.text.as_deref()).collect();
    let grounding = candidate.grounding_metadata.as_ref();
    let chunks = grounding
        .into_iter()
        .flat_map(|grounding| grounding.grounding_chunks.iter());
    let links = chunks.filter_map(|chunk| {
        let page = chunk.web.as_ref()?;
        let url = page.uri.clone()?;
        Some(Link {
            url,
            title: page.title.clone(),
        })
    });
    let queries = grounding
        .into_iter()
        .flat_map(|grounding| grounding.web_search_queries.iter());
    let queries = queries
        .map(|query| query.trim())
        .filter(|query| !query.is_empty());
    let searches = match searches {
        SearchesOffer::Shown => Searches {
            state: SearchesOffer::Shown,
            queries: queries.map(str::to_owned).collect(),
        },
        other => Searches::none(other),
    };
    let blocked = candidate
        .finish_reason
        .as_deref()
        .is_some_and(|reason| BLOCKED.contains(&reason));
    Ok(EngineAnswer {
        text,
        format: AnswerFormat::Markdown,
        links: links.filter(|link| is_web(&link.url)).collect(),
        searches,
        sponsored: Vec::new(),
        products: Vec::new(),
        model_version: wire.model_version.clone(),
        refused: blocked.then_some(true),
        reported_cost_micros: None,
        default_place: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grounded_answer_says_its_queries_and_pages() {
        let reply = json!({
            "candidates": [{
                "content": { "role": "model", "parts": [{ "text": "Acme Booking " }, { "text": "is popular." }] },
                "finishReason": "STOP",
                "groundingMetadata": {
                    "webSearchQueries": ["salon booking app", " "],
                    "groundingChunks": [{ "web": { "uri": "https://redirect.example.com/abc", "title": "acme.example.com" } }],
                },
            }],
            "modelVersion": "demo-flash-3",
        });
        let text = serde_json::to_vec(&reply).unwrap_or_default();
        let answer = read_reply(&text, SearchesOffer::Shown).expect("an answer");
        assert_eq!(answer.text, "Acme Booking is popular.");
        assert_eq!(answer.searches.queries, ["salon booking app"]);
        assert_eq!(answer.links[0].url, "https://redirect.example.com/abc");
        assert_eq!(answer.model_version.as_deref(), Some("demo-flash-3"));
        let blocked = json!({ "candidates": [{ "finishReason": "SAFETY" }] });
        let text = serde_json::to_vec(&blocked).unwrap_or_default();
        let refused = read_reply(&text, SearchesOffer::NotOffered).expect("a blocked answer");
        assert_eq!((refused.text.as_str(), refused.refused), ("", Some(true)));
    }
}
