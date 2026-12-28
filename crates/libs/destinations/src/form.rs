// SPDX-License-Identifier: Apache-2.0
//! The fields of a web form whose length the site publishes, each with the words Pinler has for it.

use ever_pinler_destination_api::{EntryProblem, FormField, FormText, ProblemCode};
use ever_pinler_text_rules::length::utf16_units;

use crate::render::EntryProfile;

/// What a field is called in a sentence.
fn called(field: &str) -> &'static str {
    match field {
        "name" => "name",
        "tagline" => "tagline",
        "short" => "short description",
        "description" => "description",
        "feature" => "list of features",
        "story" => "story",
        "priceText" => "price",
        _ => "message",
    }
}

/// The words of the product for a field, or nothing when the person writes them on the form.
fn words_for<'a>(field: &str, written: &'a EntryProfile) -> Option<&'a str> {
    match field {
        "name" => Some(&written.name),
        "tagline" | "short" => Some(&written.summary),
        "description" => Some(&written.description),
        _ => None,
    }
}

/// What the person changes when the words are too long for the field.
fn shorter(field: &str) -> &'static str {
    match field {
        "name" => "Shorten the product name in the profile",
        "description" => "Write a shorter description for this destination",
        _ => "Write a shorter summary for this destination",
    }
}

/// The fields of the form with their words, and a problem for every text longer than its field takes.
pub(crate) fn form_texts(
    fields: &[FormField],
    written: &EntryProfile,
    problems: &mut Vec<EntryProblem>,
) -> Vec<FormText> {
    let mut texts = Vec::new();
    for field in fields {
        let words = words_for(&field.name, written).filter(|words| !words.trim().is_empty());
        let length = words.map(utf16_units);
        if let (Some(length), Some(max)) = (length, field.max)
            && length > usize::try_from(max).unwrap_or(usize::MAX)
        {
            let message = format!(
                "This form takes a {} up to {max} characters. {} before approving it.",
                called(&field.name),
                shorter(&field.name)
            );
            problems.push(EntryProblem::new(ProblemCode::EntryTooLong, message));
        }
        texts.push(FormText {
            name: field.name.clone(),
            text: words.map(str::to_owned),
            min: field.min,
            max: field.max,
        });
    }
    texts
}
