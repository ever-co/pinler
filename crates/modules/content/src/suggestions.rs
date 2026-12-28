// SPDX-License-Identifier: Apache-2.0
//! Headlines from keyword research: which query comes first, and its first wording.

use std::collections::{HashMap, HashSet};

use ever_pinler_research_data_api::Run;
use ever_pinler_research_provider_api::{Observation, Observed};
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::length::utf16_units;
use ever_pinler_text_rules::limits::content::{HEADLINE, SLUG};
use ever_pinler_text_rules::words::text_key;
use serde_json::{Map, Number, Value};
use uuid::Uuid;

use crate::gate::{Gate, Rule};
use crate::planned::{NewHeadline, kept_keyword, single_spaced};
use crate::slugs::slug_for;
use crate::tables::kinds::{HeadlineOrigin, HeadlineState};

/// The operations of research that find queries.
pub(crate) const KEYWORD_RESEARCH: [&str; 2] = ["keywords", "keyword-gap"];
/// The findings of such a run that name a query.
const KEYWORD_FINDINGS: [&str; 3] = ["keyword", "keyword-gap", "keyword-suggestion"];
/// A slug in use gets the first of these that is free.
const SLUG_NUMBERS: std::ops::RangeInclusive<u8> = 2..=9;
const QUESTION_WORDS: [&str; 14] = [
    "how", "what", "why", "when", "where", "which", "who", "can", "does", "do", "is", "are",
    "should", "will",
];

/// The research a suggestion comes from.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Evidence {
    pub(crate) run: Uuid,
    pub(crate) kind: String,
    pub(crate) keyword: String,
    /// Searches a month.
    pub(crate) volume: Option<f64>,
    pub(crate) difficulty: Option<f64>,
    pub(crate) intent: Option<String>,
    /// The competitor that ranks for it, and where.
    pub(crate) competitor: Option<String>,
    pub(crate) position: Option<f64>,
    /// To two decimals.
    pub(crate) score: f64,
}

/// A query that could become an article, with its score to rank it by.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Candidate {
    evidence: Evidence,
    score: f64,
}

/// What suggesting made of the queries.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Suggested {
    pub(crate) headlines: Vec<NewHeadline>,
    /// Queries the settings or the open headlines ruled out.
    pub(crate) refused: usize,
}

/// The queries of these runs that were never planned, the best opportunity first. Of two findings with the same words
/// the better one counts. `used` holds the wording keys of every headline and query of the plan, declined ones included,
/// so a suggestion never comes back.
pub(crate) fn ranked(runs: &[Run], used: &HashSet<String>) -> Vec<Candidate> {
    let mut places: HashMap<String, usize> = HashMap::new();
    let mut best: Vec<Candidate> = Vec::new();
    let findings = runs.iter().flat_map(|run| {
        let of_run = |finding| candidate(run.id.0, finding);
        run.observations.iter().filter_map(of_run)
    });
    for found in findings {
        let key = text_key(&found.evidence.keyword);
        if key.is_empty() || used.contains(&key) {
            continue;
        }
        match places.get(&key) {
            Some(place) if found.score > best[*place].score => best[*place] = found,
            Some(_) => {}
            None => {
                places.insert(key, best.len());
                best.push(found);
            }
        }
    }
    best.sort_by(|one, other| other.score.total_cmp(&one.score));
    best
}

/// Words the best queries as headlines until `wanted` of them passed the gate or the plan is full.
pub(crate) fn suggest(
    ranked: Vec<Candidate>,
    gate: &mut Gate,
    language: &str,
    state: HeadlineState,
    wanted: usize,
) -> Suggested {
    let mut headlines = Vec::new();
    let mut refused = 0;
    for Candidate { evidence, .. } in ranked {
        if headlines.len() >= wanted {
            break;
        }
        let headline = worded(&evidence.keyword, evidence.intent.as_deref(), language);
        let slug = match slug_that_passes(gate, &headline) {
            Ok(slug) => slug,
            Err(Rule::LimitReached) => break,
            Err(_) => {
                refused += 1;
                continue;
            }
        };
        gate.accept(&headline, &slug);
        headlines.push(NewHeadline {
            headline,
            slug,
            brief: None,
            keyword: Some(kept_keyword(evidence.keyword.clone())),
            origin: HeadlineOrigin::Suggested,
            state,
            evidence: Some(evidence),
        });
    }
    Suggested { headlines, refused }
}

/// The query a finding names, with what is known about it.
fn candidate(run: Uuid, finding: &Observation) -> Option<Candidate> {
    if !KEYWORD_FINDINGS.contains(&finding.kind.as_str()) {
        return None;
    }
    let keyword = single_spaced(&finding.label);
    if keyword.is_empty() {
        return None;
    }
    let nothing = Map::new();
    let details = finding.details.as_ref().unwrap_or(&nothing);
    let number = |name: &str| details.get(name).and_then(Value::as_f64);
    let text = |name: &str| {
        let text = details.get(name).and_then(Value::as_str).map(trim);
        text.filter(|text| !text.is_empty()).map(str::to_owned)
    };
    let volume = match &finding.value {
        Some(Observed::Number(number)) => Number::as_f64(number),
        Some(Observed::Text(_)) | None => None,
    };
    let difficulty = number("difficulty");
    let score = score(&finding.kind, volume, difficulty);
    let evidence = Evidence {
        run,
        kind: finding.kind.clone(),
        keyword,
        volume,
        difficulty,
        intent: text("intent"),
        competitor: text("competitor"),
        position: number("position"),
        score: (score * 100.0).round() / 100.0,
    };
    Some(Candidate { evidence, score })
}

/// Searches a month against difficulty. A query a competitor ranks for and the project does not counts half again.
fn score(kind: &str, volume: Option<f64>, difficulty: Option<f64>) -> f64 {
    let weight = if kind == "keyword-gap" { 1.5 } else { 1.0 };
    volume.unwrap_or(10.0) / (difficulty.unwrap_or(50.0) + 10.0) * weight
}

/// The first wording of a query, or the query alone when that would be too long.
fn worded(keyword: &str, intent: Option<&str>, language: &str) -> String {
    let sentence = capitalized(keyword);
    if !language.to_lowercase().starts_with("en") {
        return sentence;
    }
    let headline = in_english(keyword, &sentence, intent);
    if utf16_units(&headline) <= HEADLINE {
        return headline;
    }
    sentence
}

/// A first wording from the query alone. The person, their agent or the writer rewords it before an article exists.
fn in_english(keyword: &str, sentence: &str, intent: Option<&str>) -> String {
    let lower = keyword.to_lowercase();
    let first = lower.split(' ').next().unwrap_or_default();
    if lower.starts_with("how to ") {
        return sentence.to_owned();
    }
    if QUESTION_WORDS.contains(&first) {
        return format!("{sentence}?");
    }
    let compares = [" vs ", " vs. ", " versus "];
    if compares.iter().any(|word| lower.contains(word)) {
        return format!("{sentence}: differences and how to choose");
    }
    if first == "best" || first == "top" {
        return format!("{sentence}, compared");
    }
    match intent {
        Some("commercial") => format!("{sentence}: what to compare before you choose"),
        Some("transactional") => format!("{sentence}: options and what to check"),
        _ => format!("{sentence}: a practical guide"),
    }
}

/// The text with its first letter in upper case.
fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(letters).collect()
}

/// The slug the headline goes into the plan with, or the rule it breaks.
fn slug_that_passes(gate: &Gate, headline: &str) -> Result<String, Rule> {
    if utf16_units(headline) > HEADLINE {
        return Err(Rule::HeadlineTooLong);
    }
    let slug = free_slug(gate, headline).ok_or(Rule::DuplicateSlug)?;
    match gate.refusal(headline, &slug) {
        Some(refusal) => Err(refusal.rule),
        None => Ok(slug),
    }
}

/// The slug of the headline, with a number behind it when another open headline has it.
fn free_slug(gate: &Gate, headline: &str) -> Option<String> {
    let slug = slug_for(headline);
    if !gate.slug_in_use(&slug) {
        return Some(slug);
    }
    // A slug is ASCII, so a cut never splits a letter.
    let longest = slug.len().min(SLUG - 2);
    let base = slug.get(..longest)?.trim_end_matches('-');
    let mut numbered = SLUG_NUMBERS.map(|number| format!("{base}-{number}"));
    numbered.find(|slug| !gate.slug_in_use(slug))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_first_headline_follows_the_query_and_its_intent() {
        for (query, intent, language, headline) in [
            (
                "how to clean a cast iron pan",
                Some("informational"),
                "en",
                "How to clean a cast iron pan",
            ),
            (
                "what is a booking widget",
                Some("informational"),
                "en",
                "What is a booking widget?",
            ),
            (
                "blue vs green",
                Some("commercial"),
                "en-GB",
                "Blue vs green: differences and how to choose",
            ),
            (
                "best scheduling apps",
                Some("commercial"),
                "en",
                "Best scheduling apps, compared",
            ),
            (
                "scheduling software",
                Some("commercial"),
                "en",
                "Scheduling software: what to compare before you choose",
            ),
            (
                "buy salon software",
                Some("transactional"),
                "en",
                "Buy salon software: options and what to check",
            ),
            (
                "appointment reminders",
                None,
                "en",
                "Appointment reminders: a practical guide",
            ),
            (
                "logiciel de rendez-vous",
                Some("commercial"),
                "fr",
                "Logiciel de rendez-vous",
            ),
        ] {
            assert_eq!(worded(query, intent, language), headline);
        }
        let long = "x".repeat(150);
        assert_eq!(worded(&long, None, "en"), format!("X{}", "x".repeat(149)));
    }

    #[test]
    fn suggestions_favour_volume_against_difficulty_and_competitor_gaps() {
        assert_eq!(score("keyword", Some(900.0), Some(20.0)), 30.0);
        assert_eq!(score("keyword-gap", Some(900.0), Some(20.0)), 45.0);
        let hard = score("keyword", Some(900.0), Some(80.0));
        assert_eq!(hard, 10.0);
        assert!(score("keyword-suggestion", None, None) < hard);
    }

    #[test]
    fn a_slug_in_use_gets_the_first_free_number() {
        let long = "a".repeat(120);
        let mut gate = Gate::default();
        for slug in ["gift-cards", "gift-cards-2"] {
            gate.accept(slug, slug);
        }
        gate.accept("long", &"a".repeat(SLUG));
        let free = |headline: &str| free_slug(&gate, headline);
        assert_eq!(free("Gift cards").as_deref(), Some("gift-cards-3"));
        let numbered = free(&long).expect("a slug");
        assert_eq!(numbered, format!("{}-2", "a".repeat(SLUG - 2)));
        for number in SLUG_NUMBERS {
            gate.accept("another", &format!("gift-cards-{number}"));
        }
        assert_eq!(free_slug(&gate, "Gift cards"), None);
    }
}
