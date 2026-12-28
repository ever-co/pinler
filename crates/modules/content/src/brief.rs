// SPDX-License-Identifier: Apache-2.0
//! What a person, an agent or a model is told before it writes the article of a headline.

use crate::checks::{SHOWN_META, SHOWN_TITLE};
use crate::settings::Choices;
use crate::tables::headline;
use crate::tables::kinds::SourceKind;

/// The instructions, one sentence or two each, in the order they are read. `has_links` says that the brief names pages
/// of the site to link to.
pub(crate) fn instructions(
    choices: &Choices,
    language: &str,
    headline: &headline::Model,
    has_links: bool,
) -> Vec<String> {
    let (shortest, longest) = SHOWN_META;
    let mut told = vec![
        reader(language, &choices.audience),
        format!(
            "The title is the page heading. Use ## for sections and keep the title within {SHOWN_TITLE} characters."
        ),
        format!("Write a meta description of {shortest} to {longest} characters."),
        "Link the source of every figure in its paragraph, or list the sources.".to_owned(),
    ];
    if let Some(keyword) = headline
        .keyword
        .as_deref()
        .filter(|query| !query.is_empty())
    {
        told.push(format!(
            "Use the query \"{keyword}\" in the title or the opening."
        ));
    }
    if !choices.excluded_competitors.is_empty() {
        let names = choices.excluded_competitors.join(", ");
        told.push(format!("Never name {names}."));
    }
    if !choices.avoid.is_empty() {
        let topics = choices.avoid.join(", ");
        told.push(format!("Stay away from {topics}."));
    }
    told.extend(source(headline));
    if has_links {
        told.push("Link to the pages in internalLinks where they help the reader.".to_owned());
    }
    told
}

fn reader(language: &str, audience: &str) -> String {
    if audience.is_empty() {
        return format!("Write in {language}.");
    }
    format!("Write in {language} for {audience}.")
}

/// How to use the story or the video the article is written from.
fn source(headline: &headline::Model) -> Option<String> {
    let address = headline.source_url.as_deref()?;
    let told = match headline.source_kind? {
        SourceKind::News => format!(
            "Report on the story at {address} with only the facts it gives, in your own words, and link it where the article first uses it."
        ),
        SourceKind::Video => format!(
            "Write from what the video at {address} says, with only the facts it gives, in your own words, and put its address alone on a line after the opening paragraph so the site shows the video."
        ),
    };
    Some(told)
}
