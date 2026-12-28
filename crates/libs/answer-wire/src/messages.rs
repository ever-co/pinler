// SPDX-License-Identifier: Apache-2.0
//! The messages interface: a system text and messages in, blocks out. A search shows its queries in blocks of their
//! own, and the text cites the pages it used.

use ever_pinler_answer_engine_api::{
    AnswerFormat, EngineAnswer, Link, Market, Searches, SearchesOffer,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::chat::note;
use crate::preset::{PresetRoute, Search};
use crate::read::{is_web, unreadable};

/// The path every preset of this interface adds to its address.
pub(crate) const PATH: &str = "messages";
/// The version of the interface the requests are written for.
pub(crate) const VERSION: &str = "2026-10-21";
/// The longest answer asked for, in tokens.
const LONGEST_ANSWER: u32 = 2_048;
/// The most searches one answer may make.
const MOST_SEARCHES: u32 = 5;

/// The body of a question to a route.
#[must_use]
pub(crate) fn body(route: &PresetRoute, prompt: &str, market: &Market) -> Value {
    let mut body = json!({
        "model": route.model,
        "max_tokens": LONGEST_ANSWER,
        "system": note(market),
        "messages": [{ "role": "user", "content": prompt }],
    });
    if route.search == Search::WebSearchTool {
        let place = json!({ "type": "approximate", "country": market.country });
        let tool = json!({
            "type": route.tool,
            "name": "web_search",
            "max_uses": MOST_SEARCHES,
            "user_location": place,
        });
        body["tools"] = json!([tool]);
    }
    body
}

#[derive(Debug, Deserialize)]
struct Wire {
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    content: Vec<Block>,
    #[serde(default)]
    stop_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Block {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    citations: Option<Vec<Cited>>,
    #[serde(default)]
    input: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct Cited {
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    title: Option<String>,
}

/// The answer in a reply, as the supplier gave it: its text blocks, the pages they cite, and the queries of its
/// searches where the route shows them.
///
/// # Errors
///
/// A reply that is no answer, for the log.
pub(crate) fn read_reply(body: &[u8], searches: SearchesOffer) -> Result<EngineAnswer, String> {
    let wire: Wire = serde_json::from_slice(body).map_err(|error| unreadable(&error))?;
    if wire.stop_reason.as_deref() == Some("pause_turn") {
        return Err("the answer paused before its end".to_owned());
    }
    if wire.content.is_empty() && wire.stop_reason.as_deref() != Some("refusal") {
        return Err("the answer has no block".to_owned());
    }
    let texts = wire.content.iter().filter(|block| block.kind == "text");
    let text: String = texts
        .clone()
        .filter_map(|block| block.text.as_deref())
        .collect();
    let cited = texts.flat_map(|block| block.citations.iter().flatten());
    let links = cited.filter_map(|cited| {
        let url = cited.url.clone()?;
        Some(Link {
            url,
            title: cited.title.clone(),
        })
    });
    let asked = wire
        .content
        .iter()
        .filter(|block| block.kind == "server_tool_use");
    let queries = asked.filter_map(|block| block.input.as_ref()?.get("query")?.as_str());
    let queries = queries
        .map(str::trim)
        .filter(|query| !query.is_empty())
        .map(str::to_owned);
    let searches = match searches {
        SearchesOffer::Shown => Searches {
            state: SearchesOffer::Shown,
            queries: queries.collect(),
        },
        other => Searches::none(other),
    };
    Ok(EngineAnswer {
        text,
        format: AnswerFormat::Markdown,
        links: links.filter(|link| is_web(&link.url)).collect(),
        searches,
        sponsored: Vec::new(),
        products: Vec::new(),
        model_version: wire.model.clone(),
        refused: (wire.stop_reason.as_deref() == Some("refusal")).then_some(true),
        reported_cost_micros: None,
        default_place: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_searches_are_shown_and_its_text_cites_pages() {
        let reply = json!({
            "model": "demo-writer-5",
            "content": [
                { "type": "server_tool_use", "name": "web_search", "input": { "query": "salon booking app" } },
                { "type": "web_search_tool_result", "content": [{ "type": "web_search_result", "url": "https://birch.example.com/" }] },
                { "type": "text", "text": "Acme Booking ", "citations": [
                    { "type": "web_search_result_location", "url": "https://acme.example.com/", "title": "Acme", "cited_text": "Acme" },
                ] },
                { "type": "text", "text": "is popular.", "citations": null },
            ],
            "stop_reason": "end_turn",
        });
        let text = serde_json::to_vec(&reply).unwrap_or_default();
        let answer = read_reply(&text, SearchesOffer::Shown).expect("an answer");
        assert_eq!(answer.text, "Acme Booking is popular.");
        assert_eq!(answer.searches.queries, ["salon booking app"]);
        let urls: Vec<&str> = answer.links.iter().map(|link| link.url.as_str()).collect();
        assert_eq!(urls, ["https://acme.example.com/"]);
        let refusal = json!({ "content": [], "stop_reason": "refusal" });
        let text = serde_json::to_vec(&refusal).unwrap_or_default();
        let refused = read_reply(&text, SearchesOffer::NotOffered).expect("a refusal");
        assert_eq!((refused.text.as_str(), refused.refused), ("", Some(true)));
        let paused = json!({ "content": [{ "type": "text", "text": "Searching" }], "stop_reason": "pause_turn" });
        let text = serde_json::to_vec(&paused).unwrap_or_default();
        assert!(
            read_reply(&text, SearchesOffer::Shown).is_err(),
            "half an answer is no answer"
        );
    }
}
