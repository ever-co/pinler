// SPDX-License-Identifier: Apache-2.0
//! Suggestions of new prompts by the writing model, from one source at a time: the site, a keyword list, questions from
//! the site's search console, the competitors or the personas. The model is asked for more than are shown, so that the
//! ones that repeat a saved prompt or each other can be left out. Two texts repeat each other when they differ only by
//! case, punctuation, a year or the order of their words.

use std::collections::HashSet;
use std::fmt::Write as _;

use ever_pinler_core::problem::Problem;
use ever_pinler_model_api::{ChatRequest, Message};
use ever_pinler_text_rules::words::text_key;
use serde::Deserialize;
use serde_json::{Value, json};

use super::prompts::{LONGEST_PROMPT, prompt_text};

/// How many suggestions one ask shows.
pub(crate) const SHOWN: usize = 5;
/// How many the model is asked for.
const ASKED: usize = 8;
/// The most saved prompts the model is shown, to steer it away from them.
const MOST_KNOWN: usize = 60;
/// The most lines of a keyword list or of questions.
pub(crate) const MOST_SEEDS: usize = 200;
/// The longest line of a keyword list or of questions.
const LONGEST_SEED: usize = 200;
/// The fewest words of a search console question.
const FEWEST_QUESTION_WORDS: usize = 3;
const MOST_TOKENS: u32 = 2_000;

const NO_SEEDS: &str = "Paste at least one line, at most 200, each at most 200 characters.";
const NO_QUESTIONS: &str = "None of these lines has three words or more, as a question has.";

/// Where suggestions start from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Site,
    Keywords,
    Questions,
    Competitors,
    Personas,
}

impl Source {
    pub(crate) const ALL: [Self; 5] = [
        Self::Site,
        Self::Keywords,
        Self::Questions,
        Self::Competitors,
        Self::Personas,
    ];

    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Site => "site",
            Self::Keywords => "keywords",
            Self::Questions => "questions",
            Self::Competitors => "competitors",
            Self::Personas => "personas",
        }
    }

    pub(crate) fn parse(written: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|source| source.key() == written)
    }

    /// What the model is told to start from.
    const fn guide(self) -> &'static str {
        match self {
            Self::Site => "Start from what the site offers and the needs it meets.",
            Self::Keywords => {
                "Start from these keyword phrases the brand cares about: turn each into the question a buyer would ask."
            }
            Self::Questions => {
                "Start from these searches people made before reaching the site: rewrite the ones that fit as questions a buyer asks an answer engine."
            }
            Self::Competitors => {
                "Start from these competitors: questions that compare them, look for alternatives or weigh one against another."
            }
            Self::Personas => {
                "Start from these buyers: questions each of them would ask, in their own situation."
            }
        }
    }
}

/// What the suggestions are about: the brand, its site and the market they are written for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Subject {
    pub(crate) name: String,
    pub(crate) host: String,
    pub(crate) path: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) country: String,
    pub(crate) language: String,
}

/// The lines of a keyword list or of search console questions, each once, as the model gets them.
pub(crate) fn seeds(written: &str, source: Source) -> Result<Vec<String>, Problem> {
    let mut lines: Vec<String> = Vec::new();
    for line in written.lines() {
        let line = prompt_text(line);
        if !line.is_empty() && !lines.contains(&line) {
            lines.push(line);
        }
    }
    let fits = lines
        .iter()
        .all(|line| line.chars().count() <= LONGEST_SEED);
    if lines.is_empty() || lines.len() > MOST_SEEDS || !fits {
        return Err(Problem::new(422, "invalid_lines", NO_SEEDS));
    }
    if source == Source::Questions {
        lines.retain(|line| line.split(' ').count() >= FEWEST_QUESTION_WORDS);
        if lines.is_empty() {
            return Err(Problem::new(422, "no_questions", NO_QUESTIONS));
        }
    }
    Ok(lines)
}

/// The question to the model: the brand and its market, where to start from, and the prompts saved already.
pub(crate) fn request(
    subject: &Subject,
    source: Source,
    seeds: &[String],
    known: &[&str],
    model: Option<&str>,
) -> ChatRequest {
    let instructions = format!(
        "You suggest questions buyers ask answer engines, for tracking how a brand is spoken of. Reply with JSON only, \
         in the given schema, with {ASKED} new questions of at most {LONGEST_PROMPT} characters. Write them in the \
         language {language} for buyers in the country {country}. Most of them must not name the brand. Never repeat \
         a question that is already tracked, not even in another word order.",
        language = subject.language,
        country = subject.country,
    );
    let site = match &subject.path {
        Some(path) => format!("the part {path} of the site {host}", host = subject.host),
        None => format!("the site {host}", host = subject.host),
    };
    let mut question = format!("The brand is \"{}\", {site}.", subject.name);
    if let Some(description) = &subject.description {
        let _ = write!(question, " {description}");
    }
    let _ = write!(question, "\n{}", source.guide());
    for seed in seeds {
        let _ = write!(question, "\n- {seed}");
    }
    if !known.is_empty() {
        question.push_str("\nTracked already:");
        for text in known.iter().take(MOST_KNOWN) {
            let _ = write!(question, "\n- {text}");
        }
    }
    let messages = vec![Message::system(instructions), Message::user(question)];
    let request = ChatRequest::new(messages, MOST_TOKENS).schema(schema());
    match model {
        Some(model) => request.model(model),
        None => request,
    }
}

/// The shape the answer must have.
pub(crate) fn schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["suggestions"],
        "properties": {
            "suggestions": { "type": "array", "items": { "type": "string" } },
        },
    })
}

/// The key two texts share when one repeats the other: their words without case, punctuation or years, in order.
pub(crate) fn near_key(text: &str) -> String {
    let key = text_key(text);
    let mut words: Vec<&str> = key.split(' ').filter(|word| !word.is_empty()).collect();
    words.sort_unstable();
    words.join(" ")
}

#[derive(Debug, Deserialize)]
struct Answer {
    suggestions: Vec<Value>,
}

/// The suggestions of an answer, at most [`SHOWN`], in the model's order: a text that is empty, too long, or repeats a
/// saved prompt or an earlier suggestion is left out.
pub(crate) fn read(answer: &str, saved: &HashSet<String>) -> Vec<String> {
    let trimmed = answer.trim();
    let inner = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .and_then(|rest| rest.strip_suffix("```"))
        .unwrap_or(trimmed);
    let Ok(answer) = serde_json::from_str::<Answer>(inner) else {
        return Vec::new();
    };
    let mut seen = saved.clone();
    let mut kept = Vec::new();
    for value in answer.suggestions {
        let Some(text) = value.as_str().map(prompt_text) else {
            continue;
        };
        let key = near_key(&text);
        let fits = !key.is_empty() && text.chars().count() <= LONGEST_PROMPT;
        if fits && seen.insert(key) {
            kept.push(text);
        }
        if kept.len() == SHOWN {
            break;
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subject() -> Subject {
        Subject {
            name: "Harbor Cafe".to_owned(),
            host: "harbor-cafe.example.com".to_owned(),
            path: None,
            description: Some("A cafe on the waterfront of Portland.".to_owned()),
            country: "US".to_owned(),
            language: "en".to_owned(),
        }
    }

    #[test]
    fn texts_repeat_each_other_by_case_punctuation_years_and_order() {
        let key = near_key("Best brunch in Portland?");
        for same in [
            "best brunch in portland",
            "Portland: best brunch in!",
            "In Portland, brunch best 2026",
        ] {
            assert_eq!(near_key(same), key, "{same}");
        }
        assert_ne!(near_key("Best brunch near Portland"), key);
    }

    #[test]
    fn an_answer_keeps_five_new_texts_in_its_order() {
        let saved = HashSet::from([near_key("Best brunch in Portland")]);
        let answer = json!({ "suggestions": [
            "Portland: best brunch in?",
            "Where to eat oysters by the water",
            "",
            "x".repeat(301),
            "Cafes with a view of the harbor",
            "where to EAT oysters by the water!",
            "Brunch spots that take bookings",
            7,
            "Quiet cafes for working in Portland",
            "Coffee roasters in Portland",
            "One too many",
        ] });
        assert_eq!(
            read(&format!("```json\n{answer}\n```"), &saved),
            vec![
                "Where to eat oysters by the water",
                "Cafes with a view of the harbor",
                "Brunch spots that take bookings",
                "Quiet cafes for working in Portland",
                "Coffee roasters in Portland",
            ]
        );
        assert_eq!(
            read("I cannot help with that.", &saved),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_request_names_the_market_the_source_and_what_is_tracked() {
        let seeds = vec!["oat milk latte".to_owned(), "harbor brunch".to_owned()];
        let asked = request(
            &subject(),
            Source::Keywords,
            &seeds,
            &["Best brunch in Portland"],
            Some("writer"),
        );
        assert!(
            asked.messages[0]
                .content
                .contains("in the language en for buyers in the country US")
        );
        let question = &asked.messages[1].content;
        let expected = "The brand is \"Harbor Cafe\", the site harbor-cafe.example.com. A cafe on the waterfront of \
                        Portland.\nStart from these keyword phrases the brand cares about: turn each into the question \
                        a buyer would ask.\n- oat milk latte\n- harbor brunch\nTracked already:\n- Best brunch in Portland";
        assert_eq!(question, expected);
        assert_eq!(asked.model.as_deref(), Some("writer"));
    }

    #[test]
    fn pasted_lines_are_read_once_and_questions_need_three_words() {
        let lines = seeds(
            "oat milk\n\n  oat   milk \nharbor brunch spots\n",
            Source::Keywords,
        );
        assert_eq!(
            lines.ok(),
            Some(vec![
                "oat milk".to_owned(),
                "harbor brunch spots".to_owned()
            ])
        );
        let questions = seeds("oat milk\nharbor brunch spots", Source::Questions);
        assert_eq!(questions.ok(), Some(vec!["harbor brunch spots".to_owned()]));
        let many: Vec<String> = (0..201).map(|line| format!("line {line}")).collect();
        let refused = [
            seeds(" \n", Source::Keywords),
            seeds("oat milk", Source::Questions),
            seeds(&"word ".repeat(60), Source::Keywords),
            seeds(&many.join("\n"), Source::Keywords),
        ];
        let codes: Vec<String> = refused
            .into_iter()
            .map(|one| {
                one.err()
                    .map_or_else(String::new, |problem| problem.code.to_string())
            })
            .collect();
        assert_eq!(
            codes,
            [
                "invalid_lines",
                "no_questions",
                "invalid_lines",
                "invalid_lines"
            ]
        );
    }
}
