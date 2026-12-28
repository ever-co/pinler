// SPDX-License-Identifier: Apache-2.0
//! The chat interface many suppliers share: messages in, a choice with its text and the pages it cites out.

use ever_pinler_answer_engine_api::{
    AnswerFormat, EngineAnswer, Link, Market, Searches, SearchesOffer,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::preset::{PresetRoute, Search};
use crate::read::{is_web, micros_of, unreadable};

/// The path every preset adds to its address.
pub(crate) const PATH: &str = "chat/completions";

/// The note that puts a question in its market.
pub(crate) fn note(market: &Market) -> String {
    format!(
        "The person asking is in the country {} and writes in the language {}. Answer as you would answer them.",
        market.country, market.language
    )
}

/// The body of a question to a route.
#[must_use]
pub(crate) fn body(route: &PresetRoute, prompt: &str, market: &Market) -> Value {
    let mut body = json!({
        "model": route.model,
        "messages": [
            { "role": "system", "content": note(market) },
            { "role": "user", "content": prompt },
        ],
    });
    match route.search {
        Search::WebSearchOptions => {
            let place =
                json!({ "type": "approximate", "approximate": { "country": market.country } });
            body["web_search_options"] = json!({ "user_location": place });
        }
        Search::RouterWeb => body["plugins"] = json!([{ "id": "web" }]),
        Search::SearchTool => body["tools"] = json!([{ "type": route.tool }]),
        Search::EnableSearch => body["enable_search"] = json!(true),
        Search::WebSearchResults => {
            let tool = json!({ "enable": true, "search_result": true });
            body["tools"] = json!([{ "type": "web_search", "web_search": tool }]);
        }
        // A preset is read only when its searches fit its interface.
        Search::None
        | Search::WebSearch
        | Search::SearchResults
        | Search::WebSearchTool
        | Search::GoogleSearch => {}
    }
    body
}

#[derive(Debug, Deserialize)]
struct Wire {
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    choices: Vec<Choice>,
    #[serde(default)]
    usage: Option<Usage>,
    #[serde(default)]
    web_search: Vec<Found>,
    #[serde(default)]
    citations: Vec<Value>,
}

#[derive(Debug, Deserialize)]
struct Choice {
    message: Message,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Message {
    #[serde(default)]
    content: Option<Value>,
    #[serde(default)]
    annotations: Vec<Annotation>,
}

#[derive(Debug, Deserialize)]
struct Annotation {
    #[serde(default)]
    url_citation: Option<Cited>,
}

#[derive(Debug, Deserialize)]
struct Cited {
    url: String,
    #[serde(default)]
    title: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Usage {
    /// What the supplier charged, in US dollars, where it says.
    #[serde(default)]
    cost: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct Found {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    link: Option<String>,
}

/// The text of a message: a string, or parts of which the text ones count.
fn text_of(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => {
            let texts = parts
                .iter()
                .filter_map(|part| part.get("text").and_then(Value::as_str));
            texts.collect::<Vec<_>>().join("")
        }
        _ => String::new(),
    }
}

/// The pages of an answer in the order the supplier gave them: those it cites in the text, then the results of its
/// search, then a plain list of addresses.
fn links_of(message: &Message, wire: &Wire) -> Vec<Link> {
    let cited = message
        .annotations
        .iter()
        .filter_map(|note| note.url_citation.as_ref());
    let cited = cited.map(|cited| Link {
        url: cited.url.clone(),
        title: cited.title.clone(),
    });
    let found = wire.web_search.iter().filter_map(|found| {
        let url = found.link.clone()?;
        Some(Link {
            url,
            title: found.title.clone(),
        })
    });
    let listed = wire
        .citations
        .iter()
        .filter_map(Value::as_str)
        .map(|url| Link {
            url: url.to_owned(),
            title: None,
        });
    let links = cited.chain(found).chain(listed);
    links.filter(|link| is_web(&link.url)).collect()
}

/// The answer in a reply, as the supplier gave it.
///
/// # Errors
///
/// A reply that is no chat answer, for the log.
pub(crate) fn read_reply(body: &[u8], searches: SearchesOffer) -> Result<EngineAnswer, String> {
    let wire: Wire = serde_json::from_slice(body).map_err(|error| unreadable(&error))?;
    let choice = wire.choices.first().ok_or("the answer has no choice")?;
    let refused = choice.finish_reason.as_deref() == Some("content_filter");
    let cost = wire.usage.as_ref().and_then(|usage| usage.cost);
    Ok(EngineAnswer {
        text: text_of(choice.message.content.as_ref()),
        format: AnswerFormat::Markdown,
        links: links_of(&choice.message, &wire),
        searches: Searches::none(searches),
        sponsored: Vec::new(),
        products: Vec::new(),
        model_version: wire.model.clone(),
        refused: refused.then_some(true),
        reported_cost_micros: cost.and_then(micros_of),
        default_place: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::TokenPrices;

    fn route(search: Search, tool: Option<&str>) -> PresetRoute {
        PresetRoute {
            id: "small".to_owned(),
            title: "Small".to_owned(),
            model: "demo-small-1".to_owned(),
            search,
            tool: tool.map(str::to_owned),
            prices: TokenPrices {
                input: 0.1,
                output: 0.2,
                search: 0.0,
            },
            seconds: None,
            free_failures: Vec::new(),
        }
    }

    #[test]
    fn each_search_is_asked_its_own_way() {
        let market = Market::new("DE", "de");
        let asked = |search, tool| body(&route(search, tool), "beste Buchungs-App", &market);
        let plain = asked(Search::None, None);
        assert_eq!(plain["model"], "demo-small-1");
        assert_eq!(
            plain["messages"][1],
            json!({ "role": "user", "content": "beste Buchungs-App" })
        );
        let note = plain["messages"][0]["content"].as_str().unwrap_or_default();
        assert!(
            note.contains("country DE") && note.contains("language de"),
            "{note}"
        );
        let options = asked(Search::WebSearchOptions, None);
        assert_eq!(
            options["web_search_options"]["user_location"]["approximate"]["country"],
            "DE"
        );
        assert_eq!(
            asked(Search::RouterWeb, None)["plugins"],
            json!([{ "id": "web" }])
        );
        let tool = asked(Search::SearchTool, Some("demo_web_search"));
        assert_eq!(tool["tools"], json!([{ "type": "demo_web_search" }]));
        assert_eq!(asked(Search::EnableSearch, None)["enable_search"], true);
        let results = asked(Search::WebSearchResults, None);
        assert_eq!(results["tools"][0]["web_search"]["search_result"], true);
    }

    #[test]
    fn an_answer_keeps_its_pages_in_the_order_given() {
        let reply = json!({
            "model": "demo-small-1-2026",
            "choices": [{
                "message": {
                    "content": [{ "type": "text", "text": "Try " }, { "type": "text", "text": "Acme." }],
                    "annotations": [
                        { "type": "url_citation", "url_citation": { "url": "https://acme.example.com/", "title": "Acme" } },
                        { "type": "file_citation" },
                        { "type": "url_citation", "url_citation": { "url": "mailto:hello@example.com" } },
                    ],
                },
                "finish_reason": "stop",
            }],
            "web_search": [{ "title": "Birch", "link": "https://birch.example.com/salons" }],
            "citations": ["https://cedar.example.com/"],
            "usage": { "prompt_tokens": 210, "completion_tokens": 640, "cost": 0.000_412_5 },
        });
        let text = serde_json::to_vec(&reply).unwrap_or_default();
        let answer = read_reply(&text, SearchesOffer::Hidden).expect("an answer");
        assert_eq!(answer.text, "Try Acme.");
        let urls: Vec<&str> = answer.links.iter().map(|link| link.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://acme.example.com/",
                "https://birch.example.com/salons",
                "https://cedar.example.com/"
            ]
        );
        assert_eq!(answer.reported_cost_micros, Some(413));
        assert_eq!(answer.model_version.as_deref(), Some("demo-small-1-2026"));
        assert_eq!(
            (answer.refused, answer.searches.state),
            (None, SearchesOffer::Hidden)
        );
    }

    #[test]
    fn a_filtered_answer_is_marked_and_a_broken_one_refused() {
        let filtered = json!({ "choices": [{ "message": { "content": null }, "finish_reason": "content_filter" }] });
        let text = serde_json::to_vec(&filtered).unwrap_or_default();
        let answer = read_reply(&text, SearchesOffer::NotOffered).expect("an answer");
        assert_eq!((answer.text.as_str(), answer.refused), ("", Some(true)));
        assert!(read_reply(b"{\"choices\": []}", SearchesOffer::NotOffered).is_err());
        assert!(read_reply(b"<html>busy</html>", SearchesOffer::NotOffered).is_err());
    }
}
