// SPDX-License-Identifier: Apache-2.0
//! The draft of a set-up: what the model is asked, the shape its answer must have, and what is kept of it.
//!
//! A draft is a proposal. Nothing of it reaches the brand, the competitors or the prompts until a person saves it.

use std::collections::BTreeSet;

use ever_pinler_answer_text::keys::{holds_name, name_key};
use ever_pinler_model_api::{ChatRequest, Message};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::ToSchema;

use crate::domain::setup::{MOST_OTHER_NAMES, domain};

/// The most competitors a draft proposes.
pub(crate) const MOST_COMPETITORS: usize = 10;
/// The most personas a draft proposes.
pub(crate) const MOST_PERSONAS: usize = 5;
/// The most prompts a draft proposes.
pub(crate) const MOST_PROMPTS: usize = 30;
/// The most tags of a prompt.
const MOST_TAGS: usize = 3;
/// The longest name, as the tables keep it.
const LONGEST_NAME: usize = 160;
/// The longest text of a persona's trait.
const LONGEST_TRAIT: usize = 300;
/// The longest prompt.
const LONGEST_PROMPT: usize = 1000;
/// The longest tag.
const LONGEST_TAG: usize = 60;
/// The longest refusal kept.
const LONGEST_REFUSAL: usize = 1000;
/// What the answer may take.
const MOST_TOKENS: u32 = 6_000;

/// A company of a draft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DraftCompany {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) other_names: Vec<String>,
    #[serde(default)]
    pub(crate) description: Option<String>,
    #[serde(default)]
    pub(crate) domains: Vec<String>,
}

/// A buyer a draft proposes to ask as.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DraftPersona {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) role: Option<String>,
    #[serde(default)]
    pub(crate) need: Option<String>,
    #[serde(default)]
    pub(crate) budget: Option<String>,
    #[serde(default)]
    pub(crate) place: Option<String>,
}

/// A prompt a draft proposes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DraftPrompt {
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) tags: Vec<String>,
    /// The name of one of the draft's personas.
    #[serde(default)]
    pub(crate) persona: Option<String>,
}

/// What set-up research proposes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Draft {
    pub(crate) brand: DraftCompany,
    #[serde(default)]
    pub(crate) competitors: Vec<DraftCompany>,
    #[serde(default)]
    pub(crate) personas: Vec<DraftPersona>,
    #[serde(default)]
    pub(crate) prompts: Vec<DraftPrompt>,
}

/// The site the research is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Subject {
    /// What the project is called.
    pub(crate) name: String,
    pub(crate) host: String,
    /// The part of the site the brand is.
    pub(crate) path: Option<String>,
    pub(crate) language: String,
    pub(crate) country: String,
}

/// What the model answered, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reading {
    Draft(Draft),
    /// The model answered in words and gave no draft: its words, shown as they are.
    Refused(String),
}

/// The request to the model.
pub(crate) fn request(subject: &Subject, model: Option<&str>) -> ChatRequest {
    let instructions = format!(
        "You prepare how a brand is tracked in answer engines. Reply with JSON only, in the given schema. Propose the \
         brand's own names and domains, at most {MOST_COMPETITORS} competitors that buyers compare it with, at most \
         {MOST_PERSONAS} buyer personas, and at most {MOST_PROMPTS} questions a buyer asks an answer engine, each with \
         1 to {MOST_TAGS} short topic tags. At least two thirds of the questions must not name the brand. Write the \
         questions in the language {language} for buyers in the country {country}.",
        language = subject.language,
        country = subject.country,
    );
    let site = match &subject.path {
        Some(path) => format!("the part {path} of the site {host}", host = subject.host),
        None => format!("the site {host}", host = subject.host),
    };
    let question = format!("The brand is {site}, a project named \"{}\".", subject.name);
    let messages = vec![Message::system(instructions), Message::user(question)];
    let request = ChatRequest::new(messages, MOST_TOKENS).schema(schema());
    match model {
        Some(model) => request.model(model),
        None => request,
    }
}

/// The shape the answer must have: every field is there, empty ones as null, and no other field.
pub(crate) fn schema() -> Value {
    let words = json!({ "type": "array", "items": { "type": "string" } });
    let maybe = json!({ "type": ["string", "null"] });
    let company = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["name", "otherNames", "description", "domains"],
        "properties": {
            "name": { "type": "string" },
            "otherNames": words,
            "description": maybe,
            "domains": words,
        },
    });
    let persona = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["name", "role", "need", "budget", "place"],
        "properties": {
            "name": { "type": "string" },
            "role": maybe,
            "need": maybe,
            "budget": maybe,
            "place": maybe,
        },
    });
    let tags = json!({ "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": MOST_TAGS });
    let prompt = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["text", "tags", "persona"],
        "properties": { "text": { "type": "string" }, "tags": tags, "persona": maybe },
    });
    let list =
        |items: Value, most: usize| json!({ "type": "array", "items": items, "maxItems": most });
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["brand", "competitors", "personas", "prompts"],
        "properties": {
            "brand": company,
            "competitors": list(company.clone(), MOST_COMPETITORS),
            "personas": list(persona, MOST_PERSONAS),
            "prompts": list(prompt, MOST_PROMPTS),
        },
    })
}

/// Reads the answer of the model: a draft within the limits, or the words it answered instead.
pub(crate) fn read(text: &str) -> Reading {
    let trimmed = text.trim();
    let inner = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .and_then(|rest| rest.strip_suffix("```"))
        .unwrap_or(trimmed);
    match serde_json::from_str::<Draft>(inner) {
        Ok(draft) => checked(draft).map_or_else(|| refused(trimmed), Reading::Draft),
        Err(_) => refused(trimmed),
    }
}

fn refused(text: &str) -> Reading {
    let words: String = text.chars().take(LONGEST_REFUSAL).collect();
    Reading::Refused(words)
}

/// The draft within its limits: names once each, valid domains only, the lists cut, and at least two thirds of the
/// prompts without the brand's name. A draft without a brand name is none.
fn checked(draft: Draft) -> Option<Draft> {
    let brand = company(draft.brand)?;
    let brand_keys: Vec<String> = names_of(&brand).map(name_key).collect();
    let mut seen: BTreeSet<String> = brand_keys.iter().cloned().collect();
    let mut competitors = Vec::new();
    for one in draft.competitors.into_iter().filter_map(company) {
        if competitors.len() < MOST_COMPETITORS && seen.insert(name_key(&one.name)) {
            competitors.push(one);
        }
    }
    let personas = personas(draft.personas);
    let persona_keys: BTreeSet<String> = personas.iter().map(|one| name_key(&one.name)).collect();
    let prompts = prompts(draft.prompts, &brand_keys, &persona_keys);
    Some(Draft {
        brand,
        competitors,
        personas,
        prompts,
    })
}

fn names_of(company: &DraftCompany) -> impl Iterator<Item = &str> {
    std::iter::once(company.name.as_str()).chain(company.other_names.iter().map(String::as_str))
}

/// A company with a usable name, its other names once each, and only the domains that are domains.
fn company(written: DraftCompany) -> Option<DraftCompany> {
    let name = fitting(&written.name, LONGEST_NAME)?;
    let mut keys = BTreeSet::from([name_key(&name)]);
    let others = written
        .other_names
        .iter()
        .filter_map(|other| fitting(other, LONGEST_NAME));
    let others = others.filter(|other| keys.insert(name_key(other)));
    let mut domains = Vec::new();
    for found in written.domains.iter().filter_map(|one| domain(one).ok()) {
        if !domains.contains(&found) {
            domains.push(found);
        }
    }
    Some(DraftCompany {
        name,
        other_names: others.take(MOST_OTHER_NAMES).collect(),
        description: written
            .description
            .and_then(|text| fitting(&text, LONGEST_TRAIT)),
        domains,
    })
}

/// A text without the spaces around it, when it has a word and fits.
fn fitting(text: &str, longest: usize) -> Option<String> {
    let text = text.trim();
    let fits = !name_key(text).is_empty() && text.chars().count() <= longest;
    fits.then(|| text.to_owned())
}

fn personas(written: Vec<DraftPersona>) -> Vec<DraftPersona> {
    let mut seen = BTreeSet::new();
    let trait_of = |text: Option<String>| text.and_then(|text| fitting(&text, LONGEST_TRAIT));
    let kept = written.into_iter().filter_map(|one| {
        let name = fitting(&one.name, LONGEST_NAME)?;
        seen.insert(name_key(&name)).then(|| DraftPersona {
            name,
            role: trait_of(one.role),
            need: trait_of(one.need),
            budget: trait_of(one.budget),
            place: trait_of(one.place),
        })
    });
    kept.take(MOST_PERSONAS).collect()
}

/// The prompts kept, in their order: each once, with its tags, and as many naming the brand as leave two thirds without.
fn prompts(
    written: Vec<DraftPrompt>,
    brand: &[String],
    personas: &BTreeSet<String>,
) -> Vec<DraftPrompt> {
    let mut seen = BTreeSet::new();
    let mut kept: Vec<(DraftPrompt, bool)> = Vec::new();
    for one in written {
        let Some(text) = fitting(&one.text, LONGEST_PROMPT) else {
            continue;
        };
        let tags = tags(&one.tags);
        if tags.is_empty() || !seen.insert(name_key(&text)) {
            continue;
        }
        let persona = one
            .persona
            .filter(|name| personas.contains(&name_key(name)));
        let branded = brand.iter().any(|name| holds_name(&text, name));
        kept.push((
            DraftPrompt {
                text,
                tags,
                persona,
            },
            branded,
        ));
    }
    let plain = kept
        .iter()
        .filter(|(_, branded)| !branded)
        .count()
        .min(MOST_PROMPTS);
    let room = (plain / 2).min(MOST_PROMPTS - plain);
    let (mut plain_left, mut branded_left) = (plain, room);
    let mut chosen = Vec::new();
    for (prompt, branded) in kept {
        let left = if branded {
            &mut branded_left
        } else {
            &mut plain_left
        };
        if *left > 0 {
            *left -= 1;
            chosen.push(prompt);
        }
    }
    chosen
}

/// At most three tags, each once whatever its case.
fn tags(written: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let fitting_tags = written.iter().filter_map(|tag| fitting(tag, LONGEST_TAG));
    let once = fitting_tags.filter(|tag| seen.insert(name_key(tag)));
    once.take(MOST_TAGS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subject() -> Subject {
        Subject {
            name: "Acme".to_owned(),
            host: "acme.example.com".to_owned(),
            path: Some("/salons".to_owned()),
            language: "en".to_owned(),
            country: "US".to_owned(),
        }
    }

    fn a_prompt(text: &str) -> Value {
        json!({ "text": text, "tags": ["booking"] })
    }

    #[test]
    fn the_request_names_the_part_of_the_site_and_the_model() {
        let request = request(&subject(), Some("model-two"));
        let question = &request.messages[1].content;
        assert!(
            question.contains("the part /salons of the site acme.example.com"),
            "{question}"
        );
        assert_eq!(request.model.as_deref(), Some("model-two"));
        assert!(request.schema.is_some());
    }

    #[test]
    fn a_draft_keeps_its_limits() {
        let competitors: Vec<Value> = (0..14)
            .map(|at| json!({ "name": format!("Rival {at}") }))
            .collect();
        let personas: Vec<Value> = (0..7)
            .map(|at| json!({ "name": format!("Buyer {at}") }))
            .collect();
        let mut prompts: Vec<Value> = (0..20)
            .map(|at| a_prompt(&format!("best salon software {at}")))
            .collect();
        prompts.extend((0..15).map(|at| a_prompt(&format!("is Acme Booking good {at}"))));
        prompts.push(json!({ "text": "a question without tags", "tags": [] }));
        let rivals = [vec![json!({ "name": "ACME BOOKING" })], competitors].concat();
        let answer = json!({
            "brand": {
                "name": " Acme Booking ",
                "otherNames": ["Acme", "acme booking", "&&"],
                "domains": ["https://www.acme.example.com/", "not a domain", "acme.example.com"],
            },
            "competitors": rivals,
            "personas": personas,
            "prompts": prompts,
        });
        let Reading::Draft(draft) = read(&format!("```json\n{answer}\n```")) else {
            panic!("a draft");
        };
        assert_eq!(draft.brand.name, "Acme Booking");
        assert_eq!(draft.brand.other_names, ["Acme"]);
        assert_eq!(draft.brand.domains, ["acme.example.com"]);
        assert_eq!(draft.competitors.len(), MOST_COMPETITORS);
        assert_eq!(
            draft.competitors[0].name, "Rival 0",
            "the brand is no competitor of itself"
        );
        assert_eq!(draft.personas.len(), MOST_PERSONAS);
        let branded = draft
            .prompts
            .iter()
            .filter(|one| one.text.contains("Acme"))
            .count();
        assert_eq!(
            (draft.prompts.len(), branded),
            (30, 10),
            "two thirds name no brand"
        );
    }

    #[test]
    fn a_prompt_keeps_three_tags_and_a_persona_of_the_draft() {
        let answer = json!({
            "brand": { "name": "Acme" },
            "personas": [{ "name": "Salon owner" }],
            "prompts": [
                { "text": "salon booking app", "tags": ["Booking", "booking", "apps", "salons", "price"], "persona": "salon OWNER" },
                { "text": "salon booking app", "tags": ["again"] },
                { "text": "hair salon software", "tags": ["software"], "persona": "Nobody" },
            ],
        });
        let Reading::Draft(draft) = read(&answer.to_string()) else {
            panic!("a draft");
        };
        assert_eq!(draft.prompts.len(), 2, "a question stands once");
        assert_eq!(draft.prompts[0].tags, ["Booking", "apps", "salons"]);
        assert_eq!(draft.prompts[0].persona.as_deref(), Some("salon OWNER"));
        assert_eq!(draft.prompts[1].persona, None);
    }

    #[test]
    fn words_in_place_of_a_draft_are_a_refusal() {
        let words = "I can't help with researching this company.";
        assert_eq!(read(words), Reading::Refused(words.to_owned()));
        let nameless = json!({ "brand": { "name": "  " } }).to_string();
        assert_eq!(read(&nameless), Reading::Refused(nameless.clone()));
    }
}
