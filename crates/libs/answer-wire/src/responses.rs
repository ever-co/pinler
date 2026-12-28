// SPDX-License-Identifier: Apache-2.0
//! The responses interface: instructions and an input in, a list of output items out, among them the message with its
//! cited pages and the results of a search.

use ever_pinler_answer_engine_api::{
    AnswerFormat, EngineAnswer, Link, Market, Searches, SearchesOffer,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::chat::note;
use crate::preset::{PresetRoute, Search};
use crate::read::{is_web, micros_of, unreadable};

/// The path every preset of this interface adds to its address.
pub(crate) const PATH: &str = "responses";

/// The body of a question to a route.
#[must_use]
pub(crate) fn body(route: &PresetRoute, prompt: &str, market: &Market) -> Value {
    let mut body = json!({
        "model": route.model,
        "instructions": note(market),
        "input": prompt,
    });
    let place = match route.search {
        Search::WebSearch => json!({ "type": "approximate", "country": market.country }),
        Search::SearchResults => json!({ "country": market.country }),
        _ => return body,
    };
    body["tools"] = json!([{ "type": "web_search", "user_location": place }]);
    body
}

#[derive(Debug, Deserialize)]
struct Wire {
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    output: Vec<Item>,
    #[serde(default)]
    citations: Vec<Value>,
    #[serde(default)]
    usage: Option<Usage>,
}

#[derive(Debug, Deserialize)]
struct Item {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    content: Vec<Part>,
    #[serde(default)]
    results: Vec<Found>,
    #[serde(default)]
    queries: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Part {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    annotations: Vec<Found>,
}

/// A page: a citation in the text, a result of a search, or an entry of a plain list.
#[derive(Debug, Deserialize)]
struct Found {
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    title: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Usage {
    /// US dollars, as a number or as an object with its total.
    #[serde(default)]
    cost: Option<Value>,
}

impl Found {
    fn link(&self) -> Option<Link> {
        let url = self.url.clone()?;
        let title = self.title.clone();
        Some(Link { url, title })
    }
}

fn cost_of(usage: &Usage) -> Option<u64> {
    let dollars = match usage.cost.as_ref()? {
        Value::Object(parts) => parts.get("total_cost")?.as_f64()?,
        other => other.as_f64()?,
    };
    micros_of(dollars)
}

fn listed(citation: &Value) -> Option<Link> {
    match citation {
        Value::String(url) => Some(Link {
            url: url.clone(),
            title: None,
        }),
        Value::Object(_) => {
            let found: Found = serde_json::from_value(citation.clone()).ok()?;
            found.link()
        }
        _ => None,
    }
}

/// The answer in a reply, as the supplier gave it: the text of its messages, the pages they cite, then the results of
/// its searches and a plain list of pages, with the queries of its searches where the route shows them.
///
/// # Errors
///
/// A reply that is no answer, for the log.
pub(crate) fn read_reply(body: &[u8], searches: SearchesOffer) -> Result<EngineAnswer, String> {
    let wire: Wire = serde_json::from_slice(body).map_err(|error| unreadable(&error))?;
    let messages: Vec<&Item> = wire
        .output
        .iter()
        .filter(|item| item.kind == "message")
        .collect();
    if messages.is_empty() {
        return Err("the answer has no message".to_owned());
    }
    let parts = messages.iter().flat_map(|item| item.content.iter());
    let texts = parts.clone().filter(|part| part.kind == "output_text");
    let text: String = texts
        .clone()
        .filter_map(|part| part.text.as_deref())
        .collect();
    let refused = parts.clone().any(|part| part.kind == "refusal");
    let cited = texts
        .flat_map(|part| part.annotations.iter())
        .filter_map(Found::link);
    let results = wire
        .output
        .iter()
        .flat_map(|item| item.results.iter())
        .filter_map(Found::link);
    let plain = wire.citations.iter().filter_map(listed);
    let links = cited
        .chain(results)
        .chain(plain)
        .filter(|link| is_web(&link.url));
    let queries = wire.output.iter().flat_map(|item| item.queries.iter());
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
    Ok(EngineAnswer {
        text,
        format: AnswerFormat::Markdown,
        links: links.collect(),
        searches,
        sponsored: Vec::new(),
        products: Vec::new(),
        model_version: wire.model.clone(),
        refused: refused.then_some(true),
        reported_cost_micros: wire.usage.as_ref().and_then(cost_of),
        default_place: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_of_its_messages_comes_with_the_pages_they_cite() {
        let reply = json!({
            "model": "demo-search-2",
            "output": [
                { "type": "web_search_call", "action": { "query": "salon booking app" } },
                { "type": "message", "content": [
                    { "type": "output_text", "text": "Acme Booking is popular.", "annotations": [
                        { "type": "url_citation", "url": "https://acme.example.com/", "title": "Acme" },
                    ] },
                ] },
                { "type": "search_results", "queries": ["salon booking app", " "],
                  "results": [{ "url": "https://birch.example.com/", "title": "Birch" }] },
            ],
            "citations": ["https://cedar.example.com/", { "url": "ftp://files.example.com/" }],
            "usage": { "cost": 0.0061 },
        });
        let text = serde_json::to_vec(&reply).unwrap_or_default();
        let answer = read_reply(&text, SearchesOffer::Shown).expect("an answer");
        assert_eq!(answer.text, "Acme Booking is popular.");
        assert_eq!(answer.searches.queries, ["salon booking app"]);
        let hidden = read_reply(&text, SearchesOffer::Hidden).expect("an answer");
        assert!(
            hidden.searches.queries.is_empty(),
            "a route that hides its searches shows no query"
        );
        let urls: Vec<&str> = answer.links.iter().map(|link| link.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://acme.example.com/",
                "https://birch.example.com/",
                "https://cedar.example.com/"
            ]
        );
        assert_eq!(answer.reported_cost_micros, Some(6_100));
        let total = json!({ "output": [{ "type": "message", "content": [{ "type": "refusal" }] }],
            "usage": { "cost": { "total_cost": 0.0042 } } });
        let text = serde_json::to_vec(&total).unwrap_or_default();
        let refused = read_reply(&text, SearchesOffer::NotOffered).expect("a refusal");
        assert_eq!(
            (refused.refused, refused.reported_cost_micros),
            (Some(true), Some(4_200))
        );
        assert!(read_reply(b"{\"output\": []}", SearchesOffer::NotOffered).is_err());
    }
}
