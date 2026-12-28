// SPDX-License-Identifier: Apache-2.0
//! Translations of a prompt into other languages, as a model writes them: drafts a person reads and changes before any
//! of them is saved as a variant.

use ever_pinler_model_api::{ChatRequest, Message};
use serde::Deserialize;
use serde_json::{Value, json};

use super::prompts::{LONGEST_PROMPT, prompt_text};

/// The most languages of one translation.
pub(crate) const MOST_LANGUAGES: usize = 10;
/// The most tokens of an answer: a prompt is short.
const MOST_TOKENS: u32 = 2_000;

/// One translation, as a draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Draft {
    pub(crate) language: String,
    pub(crate) text: String,
}

/// The question to the model: the prompt, its language and the languages wanted.
pub(crate) fn request(
    text: &str,
    from: &str,
    languages: &[String],
    model: Option<&str>,
) -> ChatRequest {
    let instructions = "You translate the questions buyers ask answer engines. Reply with JSON only, in the given \
         schema, with one translation for each language asked, written as a buyer in that language would ask it. Keep \
         the names of brands, products and places as they are.";
    let question = format!(
        "Translate from the language {from} into the languages {}:\n{}",
        languages.join(", "),
        text.replace(['\r', '\n'], " ")
    );
    let messages = vec![Message::system(instructions), Message::user(question)];
    let request = ChatRequest::new(messages, MOST_TOKENS).schema(schema(languages));
    match model {
        Some(model) => request.model(model),
        None => request,
    }
}

/// The shape the answer must have.
pub(crate) fn schema(languages: &[String]) -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["translations"],
        "properties": {
            "translations": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["language", "text"],
                    "properties": {
                        "language": { "type": "string", "enum": languages },
                        "text": { "type": "string" },
                    },
                },
            },
        },
    })
}

#[derive(Debug, Deserialize)]
struct Answer {
    translations: Vec<Value>,
}

#[derive(Debug, Deserialize)]
struct Line {
    language: String,
    text: String,
}

/// The drafts of an answer, in the order of the languages asked. A language not asked, asked twice, or a text that is
/// empty or too long is left out.
pub(crate) fn read(answer: &str, languages: &[String]) -> Vec<Draft> {
    let trimmed = answer.trim();
    let inner = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .and_then(|rest| rest.strip_suffix("```"))
        .unwrap_or(trimmed);
    let Ok(answer) = serde_json::from_str::<Answer>(inner) else {
        return Vec::new();
    };
    let lines: Vec<Line> = answer
        .translations
        .into_iter()
        .filter_map(|value| serde_json::from_value(value).ok())
        .collect();
    let mut drafts = Vec::new();
    for language in languages {
        let Some(line) = lines.iter().find(|line| line.language == *language) else {
            continue;
        };
        let text = prompt_text(&line.text);
        let fits = !text.is_empty() && text.chars().count() <= LONGEST_PROMPT;
        if fits {
            drafts.push(Draft {
                language: language.clone(),
                text,
            });
        }
    }
    drafts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_names_both_languages_and_keeps_the_prompt_on_one_line() {
        let languages = vec!["de".to_owned(), "fr".to_owned()];
        let asked = request("Best cafe\nnear the harbor", "en", &languages, None);
        assert!(
            asked.messages[1]
                .content
                .ends_with("into the languages de, fr:\nBest cafe near the harbor")
        );
        let wanted = asked.schema.as_ref().map(|schema| {
            schema["properties"]["translations"]["items"]["properties"]["language"]["enum"].clone()
        });
        assert_eq!(wanted, Some(json!(["de", "fr"])));
    }

    #[test]
    fn drafts_follow_the_languages_asked_and_leave_out_the_rest() {
        let languages = vec!["de".to_owned(), "fr".to_owned(), "es".to_owned()];
        let answer = json!({ "translations": [
            { "language": "fr", "text": "  Le meilleur café   près du port " },
            { "language": "it", "text": "Il miglior caffè" },
            { "language": "de", "text": "Das beste Café am Hafen" },
            { "language": "de", "text": "Ein zweites" },
            { "language": "es", "text": "" },
        ] });
        let drafts = read(&answer.to_string(), &languages);
        let shown: Vec<(&str, &str)> = drafts
            .iter()
            .map(|draft| (draft.language.as_str(), draft.text.as_str()))
            .collect();
        assert_eq!(
            shown,
            vec![
                ("de", "Das beste Café am Hafen"),
                ("fr", "Le meilleur café près du port"),
            ]
        );
        assert_eq!(read("Sorry, no.", &languages), Vec::new());
    }
}
