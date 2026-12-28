// SPDX-License-Identifier: Apache-2.0
//! The questions a buyer would ask an answer engine without knowing the product: one wording of each, and suggestions
//! from what a project already knows.

use std::collections::{HashMap, HashSet};

use ever_pinler_keyword_score::score;
use ever_pinler_research_data_api::{Observation, Observed};
use ever_pinler_text_rules::characters::{is_space, trim};
use ever_pinler_text_rules::length::utf16_units;
use ever_pinler_text_rules::limits::buyer_questions::QUESTION_LENGTH;
use ever_pinler_text_rules::words::{mentions, text_key};
use serde_json::{Map, Number, Value};

/// The operations whose findings are keywords.
pub(crate) const KEYWORD_OPERATIONS: [&str; 2] = ["keywords", "keyword-gap"];
/// The kinds of finding that name a keyword.
const KEYWORD_KINDS: [&str; 3] = ["keyword", "keyword-gap", "keyword-suggestion"];

/// A keyword that starts with one of these is a question already.
const QUESTION_WORDS: [&str; 15] = [
    "how", "what", "which", "why", "where", "who", "when", "can", "is", "are", "does", "do",
    "should", "will", "could",
];

/// What a buyer calls a product of a kind. The kind "other" has no word.
const KIND_NOUNS: [(&str, &str); 13] = [
    ("mcp-server", "MCP server"),
    ("ai-agent", "AI agent"),
    ("library", "library"),
    ("cli", "command-line tool"),
    ("developer-tool", "developer tool"),
    ("web-app", "web app"),
    ("saas", "software"),
    ("api", "API"),
    ("dataset", "dataset"),
    ("plugin", "plugin"),
    ("mobile-app", "mobile app"),
    ("desktop-app", "desktop app"),
    ("template", "template"),
];

/// A keyword of the project's research.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(test, derive(serde::Deserialize))]
#[cfg_attr(test, serde(rename_all = "camelCase"))]
pub(crate) struct KeywordIdea {
    pub(crate) keyword: String,
    /// Searches a month, as the supplier wrote the number.
    pub(crate) volume: Option<Number>,
    pub(crate) score: f64,
    pub(crate) run_id: String,
}

/// Where a suggestion comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "camelCase"))]
pub(crate) enum Source {
    Keyword,
    Category,
    Competitor,
}

/// A question worth asking, with what it was made from.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "camelCase"))]
pub(crate) struct Suggestion {
    pub(crate) question: String,
    pub(crate) source: Source,
    pub(crate) basis: String,
    pub(crate) run_id: Option<String>,
    pub(crate) volume: Option<Number>,
}

/// What suggestions are made from.
#[derive(Debug, Clone)]
#[cfg_attr(test, derive(serde::Deserialize))]
#[cfg_attr(test, serde(rename_all = "camelCase"))]
pub(crate) struct Known {
    pub(crate) keywords: Vec<KeywordIdea>,
    pub(crate) categories: Vec<String>,
    pub(crate) kind: Option<String>,
    pub(crate) competitors: Vec<String>,
    pub(crate) brand_terms: Vec<String>,
    pub(crate) saved: Vec<String>,
    pub(crate) language: String,
    pub(crate) limit: usize,
}

/// A question on one line without spaces around it.
pub(crate) fn question_text(text: &str) -> String {
    let words = trim(text).split(is_space).filter(|word| !word.is_empty());
    words.collect::<Vec<&str>>().join(" ")
}

/// Two questions that differ only in case, punctuation or a year are the same question; the first wording is kept.
pub(crate) fn unique_questions(list: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut kept = Vec::new();
    for item in list {
        let question = question_text(item);
        let key = text_key(&question);
        if !key.is_empty() && seen.insert(key) {
            kept.push(question);
        }
    }
    kept
}

/// The number a finding holds, as a double and as written.
fn number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|number| number.is_finite())
}

/// The keyword a finding names, with how much it is worth writing about.
fn idea(run_id: &str, finding: &Observation) -> Option<KeywordIdea> {
    if !KEYWORD_KINDS.contains(&finding.kind.as_str()) {
        return None;
    }
    let keyword = question_text(&finding.label);
    if keyword.is_empty() {
        return None;
    }
    let volume = match &finding.value {
        Some(Observed::Number(volume)) => Some(volume.clone()),
        _ => None,
    };
    let difficulty = finding.details.as_ref();
    let difficulty = difficulty
        .and_then(|details| details.get("difficulty"))
        .and_then(number);
    let searches = volume.as_ref().and_then(Number::as_f64);
    Some(KeywordIdea {
        score: score(&finding.kind, searches, difficulty),
        keyword,
        volume,
        run_id: run_id.to_owned(),
    })
}

/// The keywords of some runs, each once with its best score, in the order they were first found.
pub(crate) fn keyword_ideas<'a>(
    findings: impl IntoIterator<Item = (&'a str, &'a Observation)>,
) -> Vec<KeywordIdea> {
    let mut places: HashMap<String, usize> = HashMap::new();
    let mut ideas: Vec<KeywordIdea> = Vec::new();
    for (run_id, finding) in findings {
        let Some(found) = idea(run_id, finding) else {
            continue;
        };
        let key = text_key(&found.keyword);
        let Some(place) = places.get(&key).copied() else {
            places.insert(key, ideas.len());
            ideas.push(found);
            continue;
        };
        if let Some(kept) = ideas.get_mut(place).filter(|kept| kept.score < found.score) {
            *kept = found;
        }
    }
    ideas
}

/// The first letter in capitals.
fn capitalized(text: &str) -> String {
    let mut characters = text.chars();
    let Some(first) = characters.next() else {
        return String::new();
    };
    if first.len_utf16() > 1 {
        return text.to_owned();
    }
    first.to_uppercase().chain(characters).collect()
}

fn is_question(keyword: &str) -> bool {
    let first = keyword.split(' ').next().unwrap_or_default();
    QUESTION_WORDS.contains(&first.to_lowercase().as_str())
}

fn asked(keyword: &str) -> String {
    let question = capitalized(keyword);
    if question.ends_with('?') {
        return question;
    }
    question + "?"
}

/// A subject without "best" or "top" in front, since the question says it.
fn plain_subject(subject: &str) -> &str {
    for word in ["best", "top"] {
        let start = subject.get(..word.len());
        if !start.is_some_and(|start| start.eq_ignore_ascii_case(word)) {
            continue;
        }
        let rest = &subject[word.len()..];
        if rest.starts_with(is_space) {
            return rest.trim_start_matches(is_space);
        }
    }
    subject
}

fn best_of(subject: &str) -> String {
    format!("What is the best {}?", plain_subject(subject))
}

fn lower_unless_acronym(text: &str) -> String {
    let words = text.split(' ').map(|word| {
        let acronym = utf16_units(word) > 1 && word == word.to_uppercase();
        if acronym {
            return word.to_owned();
        }
        word.to_lowercase()
    });
    words.collect::<Vec<String>>().join(" ")
}

/// A category with what a buyer calls a product of this kind, unless it says so already.
fn category_phrase(category: &str, kind: Option<&str>) -> String {
    let subject = lower_unless_acronym(&question_text(category));
    let noun = KIND_NOUNS
        .iter()
        .find(|(name, _)| Some(*name) == kind)
        .map(|(_, noun)| *noun);
    let Some(noun) = noun else {
        return subject;
    };
    if subject.to_lowercase().ends_with(&noun.to_lowercase()) {
        return subject;
    }
    format!("{subject} {noun}")
}

fn from_keyword(idea: KeywordIdea, english: bool) -> Suggestion {
    let keyword = question_text(&idea.keyword);
    let question = match (english, is_question(&keyword)) {
        (true, true) => asked(&keyword),
        (true, false) => best_of(&keyword),
        (false, _) => capitalized(&keyword),
    };
    Suggestion {
        question,
        source: Source::Keyword,
        basis: keyword,
        run_id: Some(idea.run_id),
        volume: idea.volume,
    }
}

fn from_words(question: String, source: Source, basis: &str) -> Suggestion {
    Suggestion {
        question,
        source,
        basis: basis.to_owned(),
        run_id: None,
        volume: None,
    }
}

/// Every candidate, the likeliest first: the project's keywords that are questions already, its categories, the
/// alternatives to each competitor, then the other keywords.
fn candidates(known: &Known) -> Vec<Suggestion> {
    let english = known.language.to_lowercase().starts_with("en");
    let mut ranked = known.keywords.clone();
    ranked.sort_by(|one, other| {
        let order = other.score.partial_cmp(&one.score);
        order.unwrap_or(std::cmp::Ordering::Equal)
    });
    let is_shaped = |idea: &KeywordIdea| is_question(&question_text(&idea.keyword));
    let (shaped, others): (Vec<_>, Vec<_>) = ranked.into_iter().partition(is_shaped);
    let mut candidates: Vec<Suggestion> = Vec::new();
    candidates.extend(shaped.into_iter().map(|idea| from_keyword(idea, english)));
    if english {
        candidates.extend(known.categories.iter().map(|category| {
            let phrase = category_phrase(category, known.kind.as_deref());
            from_words(best_of(&phrase), Source::Category, category)
        }));
        candidates.extend(known.competitors.iter().map(|competitor| {
            let question = format!("What are the best alternatives to {competitor}?");
            from_words(question, Source::Competitor, competitor)
        }));
    }
    candidates.extend(others.into_iter().map(|idea| from_keyword(idea, english)));
    candidates
}

/// Questions worth asking. None names the product, since such a question measures how well the brand is known and not
/// whether buyers find it, and none repeats a saved one.
pub(crate) fn suggest_questions(known: &Known) -> Vec<Suggestion> {
    let mut seen: HashSet<String> = known.saved.iter().map(|saved| text_key(saved)).collect();
    let mut kept = Vec::new();
    for candidate in candidates(known) {
        if kept.len() >= known.limit {
            break;
        }
        let question = candidate.question.as_str();
        let names_product = || {
            known
                .brand_terms
                .iter()
                .any(|term| mentions(question, term))
        };
        if utf16_units(question) > QUESTION_LENGTH || names_product() {
            continue;
        }
        let key = text_key(question);
        if !key.is_empty() && seen.insert(key) {
            kept.push(candidate);
        }
    }
    kept
}

/// The values of an answer route for one question. Pinler fills the question, the product's name and the competitors.
pub(crate) fn question_input(
    options: &Map<String, Value>,
    question: &str,
    brand: &str,
    competitors: &[String],
) -> Map<String, Value> {
    let mut input = options.clone();
    input.insert("prompt".to_owned(), Value::from(question));
    if !brand.is_empty() {
        input.insert("brand".to_owned(), Value::from(brand));
    }
    if !competitors.is_empty() {
        let list = competitors.join(", ");
        input.insert("comparisonDomains".to_owned(), Value::from(list));
    }
    input
}
