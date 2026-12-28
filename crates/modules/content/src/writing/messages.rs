// SPDX-License-Identifier: Apache-2.0
//! What Pinler sends a writing model for an article, word for word as the old server did
//! (`tests/golden/writing/article-messages.json`).

use ever_pinler_model_api::{ChatRequest, Message};
use ever_pinler_projects_api::Project;
use serde_json::{Value, json};

use crate::checks::{SHORT_ARTICLE_WORDS, SHOWN_META, SHOWN_TITLE};
use crate::settings::Choices;
use crate::tables::headline;

/// The most tokens the answer may have.
pub(crate) const MOST_TOKENS: u32 = 32_000;

/// Everything a model has to know about the article.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wanted<'a> {
    pub(crate) headline: &'a headline::Model,
    pub(crate) project: &'a Project,
    pub(crate) choices: &'a Choices,
    pub(crate) links: &'a [SiteLink],
}

/// A page of the site the article may link to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SiteLink {
    pub(crate) url: String,
    pub(crate) title: Option<String>,
}

impl Wanted<'_> {
    /// The one request an attempt makes.
    pub(crate) fn request(&self) -> ChatRequest {
        let messages = vec![Message::system(self.rules()), Message::user(self.asked())];
        ChatRequest::new(messages, MOST_TOKENS).schema(schema())
    }

    fn language(&self) -> &str {
        let chosen = self.choices.language.as_deref();
        chosen.unwrap_or(&self.project.language)
    }

    fn rules(&self) -> String {
        let project = self.project;
        let choices = self.choices;
        let (least, most) = SHOWN_META;
        let mut rules = vec![
            format!("Write in {}.", self.language()),
            format!(
                "Keep the title within {SHOWN_TITLE} characters. It is the page heading, so the body never repeats it and uses ## for its sections."
            ),
            format!("Write a meta description of {least} to {most} characters."),
            format!(
                "Write at least {SHORT_ARTICLE_WORDS} words. Open with a paragraph that answers the headline directly."
            ),
            self.facts().to_owned(),
            format!(
                "Never invent customers, reviews, awards or results for {}.",
                project.name
            ),
        ];
        if !self.links.is_empty() {
            rules.push("Link to the site pages listed below where they help the reader, with link words that say what the reader finds there. Skip the ones that do not fit.".to_owned());
        }
        if !choices.audience.is_empty() {
            rules.push(format!("Write for {}.", choices.audience));
        }
        if let Some(query) = filled(self.headline.keyword.as_deref()) {
            rules.push(format!(
                "Use the query \"{query}\" in the title or the first 100 words."
            ));
        }
        if !choices.excluded_competitors.is_empty() {
            let names = choices.excluded_competitors.join(", ");
            rules.push(format!("Never name {names}."));
        }
        if !choices.avoid.is_empty() {
            let topics = choices.avoid.join(", ");
            rules.push(format!("Stay away from these topics: {topics}."));
        }
        let rules: Vec<String> = rules.iter().map(|rule| format!("- {rule}")).collect();
        format!(
            "You write articles for {}, the site at {}, for readers in {}. Answer with one JSON object holding the title, the meta description and the article body.\n\n{}",
            project.name,
            project.domain,
            project.market,
            rules.join("\n")
        )
    }

    /// A model links only to pages Pinler knows are on the site, never to an address it would have to guess.
    const fn facts(&self) -> &'static str {
        if self.links.is_empty() {
            return "You cannot check facts on the web, so give no statistics, prices, dates, quotes or links. Explain and compare instead. The person who approves the article adds sources.";
        }
        "You cannot check facts on the web, so give no statistics, prices, dates or quotes, and link to no page outside the list of site pages below. Explain and compare instead. The person who approves the article adds sources."
    }

    fn asked(&self) -> String {
        let headline = self.headline;
        let mut asked = vec![format!("Headline: {}", headline.headline)];
        if let Some(query) = filled(headline.keyword.as_deref()) {
            asked.push(format!("Search query: {query}"));
            asked.extend(found(headline));
        }
        if let Some(notes) = filled(headline.brief.as_deref()) {
            asked.push(format!("Notes from the plan: {notes}"));
        }
        if !self.choices.cover.is_empty() {
            let topics = self.choices.cover.join(", ");
            asked.push(format!("Topics the site covers: {topics}."));
        }
        if !self.links.is_empty() {
            let pages: Vec<String> = self.links.iter().map(SiteLink::line).collect();
            let pages = pages.join("\n");
            asked.push(format!("Site pages you can link to:\n{pages}"));
        }
        asked.join("\n")
    }
}

impl SiteLink {
    fn line(&self) -> String {
        self.title.as_ref().map_or_else(
            || format!("- {}", self.url),
            |title| format!("- {title}: {}", self.url),
        )
    }
}

fn filled(text: Option<&str>) -> Option<&str> {
    text.filter(|text| !text.is_empty())
}

/// What the research found for the query.
fn found(headline: &headline::Model) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(volume) = headline.volume {
        parts.push(format!("about {volume} searches a month"));
    }
    if let Some(difficulty) = headline.difficulty {
        parts.push(format!("difficulty {difficulty} of 100"));
    }
    if let Some(intent) = filled(headline.intent.as_deref()) {
        parts.push(format!("{intent} intent"));
    }
    if parts.is_empty() {
        return None;
    }
    let parts = parts.join(", ");
    Some(format!("What the research found for this query: {parts}."))
}

/// The object the answer must be. Structured output wants `additionalProperties` to be false in every object.
pub(crate) fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "title": { "type": "string", "description": "The page heading, without Markdown." },
            "metaDescription": { "type": "string", "description": "The meta description, plain text." },
            "markdown": { "type": "string", "description": "The article body in Markdown, without the title." },
        },
        "required": ["title", "metaDescription", "markdown"],
        "additionalProperties": false,
    })
}
