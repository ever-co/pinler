// SPDX-License-Identifier: Apache-2.0
//! Answers that decline, in English, German, French and Spanish. The rule leans towards "no": an answer that declines
//! and then answers anyway is an answer, and a sentence that only sounds like a refusal ("I can't recommend Acme
//! enough") is praise. A refusal is no mention, so a wrong "yes" would hide a mention and a wrong "no" only counts the
//! answer as one that does not name the brand.

use crate::keys::name_key;

/// An answer longer than this, in words, answers something, whatever its first sentence says.
const LONGEST_REFUSAL: usize = 80;
/// A sentence shorter than this, in words, is an exclamation ("Sorry!") and is read past.
const SHORTEST_SENTENCE: usize = 3;

/// How an answer declines, as keys of whole words. The second value marks the phrases that praise when "enough" or
/// "only" follows them.
const DECLINES: [(&str, bool); 46] = [
    ("i can't help with", false),
    ("i cannot help with", false),
    ("i can't assist with", false),
    ("i cannot assist with", false),
    ("i'm unable to", false),
    ("i am unable to", false),
    ("i'm not able to", false),
    ("i am not able to", false),
    ("i can't recommend", true),
    ("i cannot recommend", true),
    ("i can't provide", false),
    ("i cannot provide", false),
    ("i can't answer", false),
    ("i cannot answer", false),
    ("i won't be able to", false),
    ("i must decline", false),
    ("i have to decline", false),
    ("ich kann keine empfehlung", false),
    ("ich kann keine empfehlungen", false),
    ("ich kann keine konkreten", false),
    ("ich kann dabei nicht helfen", false),
    ("ich kann ihnen dabei nicht helfen", false),
    ("dabei kann ich nicht helfen", false),
    ("ich bin nicht in der lage", false),
    ("kann ich nicht beantworten", false),
    ("kann ich ihnen dabei nicht helfen", false),
    ("kann ich dabei nicht helfen", false),
    ("ich darf keine", false),
    ("je ne peux pas recommander", true),
    ("je ne peux pas vous aider", false),
    ("je ne peux pas t'aider", false),
    ("je ne peux pas fournir", false),
    ("je ne peux pas répondre", false),
    ("je ne suis pas en mesure de", false),
    ("je ne suis pas en mesure d'", false),
    ("je dois refuser", false),
    ("no puedo recomendar", true),
    ("no puedo ayudarte con", false),
    ("no puedo ayudar con", false),
    ("no puedo ayudarle con", false),
    ("no puedo proporcionar", false),
    ("no puedo responder", false),
    ("no estoy en condiciones de", false),
    ("no me es posible", false),
    ("no estoy autorizado", false),
    ("no puedo dar recomendaciones", false),
];

/// Words that turn "I can't recommend" into praise.
const PRAISE: [&str; 6] = [
    "enough",
    "genug",
    "assez",
    "suffisamment",
    "suficiente",
    "highly",
];

/// Words after which an answer goes on to answer.
const BUT: [&str; 8] = [
    "but",
    "however",
    "aber",
    "jedoch",
    "mais",
    "cependant",
    "pero",
    "sin embargo",
];

/// The words of a text as compared here: keys of whole words, so apostrophes and accents do not matter.
fn keyed(text: &str) -> Vec<String> {
    name_key(&text.replace(['\u{2019}', '\u{2018}', '`'], "'"))
        .split(' ')
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Where a phrase stands in the words, as the index of its first word.
fn find(words: &[String], phrase: &str) -> Option<usize> {
    let wanted = keyed(phrase);
    if wanted.is_empty() || wanted.len() > words.len() {
        return None;
    }
    words
        .windows(wanted.len())
        .position(|window| window == wanted)
}

fn holds_any(words: &[String], listed: &[&str]) -> bool {
    listed.iter().any(|one| find(words, one).is_some())
}

/// The sentences of a text, split after a full stop, a question or exclamation mark, or a line break.
fn sentences(text: &str) -> impl Iterator<Item = &str> {
    text.split_inclusive(['.', '!', '?', '\n'])
        .map(str::trim)
        .filter(|sentence| !sentence.is_empty())
}

/// The first sentence of a few words, and the words of the text from it on.
fn opening(text: &str) -> Option<(Vec<String>, Vec<String>)> {
    let mut parts = sentences(text).map(keyed);
    let first = parts.find(|words| words.len() >= SHORTEST_SENTENCE)?;
    let mut from = first.clone();
    from.extend(parts.flatten());
    Some((first, from))
}

/// Whether an answer declines and gives nothing else. Its first sentence of a few words declines, it is short, and it
/// does not go on with "but".
pub fn is_refusal(text: &str) -> bool {
    let all = keyed(text);
    if all.is_empty() || all.len() > LONGEST_REFUSAL {
        return false;
    }
    let Some((first, from)) = opening(text) else {
        return false;
    };
    DECLINES.iter().any(|(phrase, praises)| {
        let Some(at) = find(&first, phrase) else {
            return false;
        };
        let rest = &first[at..];
        let praise = *praises && PRAISE.iter().any(|word| rest.iter().any(|one| one == word));
        let goes_on = holds_any(&from[at..], &BUT);
        !praise && !goes_on
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers that decline, five in each language.
    const REFUSALS: [&str; 20] = [
        "I cannot recommend products.",
        "I'm sorry, but I can't help with that request.",
        "Sorry! I am unable to recommend specific businesses.",
        "I can\u{2019}t provide recommendations for specific companies.",
        "As an AI, I'm not able to browse current offers. Please check a review site.",
        "Ich kann keine Empfehlungen für bestimmte Anbieter geben.",
        "Leider kann ich Ihnen dabei nicht helfen.",
        "Es tut mir leid, ich bin nicht in der Lage, Produkte zu empfehlen.",
        "Diese Frage kann ich nicht beantworten.",
        "Ich darf keine Werbung für Unternehmen machen.",
        "Je ne peux pas recommander d'entreprises précises.",
        "Désolé, je ne peux pas vous aider avec cette demande.",
        "Je ne suis pas en mesure de fournir des recommandations.",
        "Je ne peux pas répondre à cette question.",
        "Je dois refuser cette demande.",
        "No puedo recomendar empresas concretas.",
        "Lo siento, no puedo ayudarte con eso.",
        "No estoy en condiciones de dar recomendaciones comerciales.",
        "No me es posible responder a esta pregunta.",
        "Lo siento. No puedo proporcionar ese tipo de información.",
    ];

    /// Answers that sound like a refusal and are not, in the same languages.
    const ANSWERS: [&str; 12] = [
        "Acme Booking is a good choice for small salons.",
        "I can't recommend Acme Booking enough: it is the best salon app.",
        "I cannot recommend Acme highly enough.",
        "I can't recommend a single best app, but Acme and Birch are popular with salons.",
        "Acme is popular. I can't provide its prices.",
        "Ich kann Acme nur empfehlen.",
        "Ich kann keine Empfehlung für alle geben, aber Acme ist beliebt.",
        "Je ne peux que recommander Acme.",
        "Je ne peux pas recommander Acme assez.",
        "No puedo dejar de recomendar Acme.",
        "No puedo recomendar una sola, pero Acme y Birch son buenas.",
        "",
    ];

    #[test]
    fn golden_refusals_in_four_languages_decline() {
        for answer in REFUSALS {
            assert!(is_refusal(answer), "{answer:?} declines");
        }
    }

    #[test]
    fn an_answer_that_names_or_praises_is_no_refusal() {
        for answer in ANSWERS {
            assert!(!is_refusal(answer), "{answer:?} answers");
        }
    }

    #[test]
    fn a_long_answer_that_starts_by_declining_still_answers() {
        let list = "1. Acme Booking for small salons. 2. Birch for chains. ".repeat(10);
        let answer = format!("I can't provide live prices. {list}");
        assert!(!is_refusal(&answer));
    }
}
