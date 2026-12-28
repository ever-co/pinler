// SPDX-License-Identifier: Apache-2.0
//! The article in the answer of a model (`tests/golden/writing/article-replies.json`).

use ever_pinler_text_rules::characters::{is_space, trim};
use ever_pinler_text_rules::length::utf16_units;
use serde_json::Value;

use crate::drafts::{ARTICLE_TITLE, MARKDOWN, META_DESCRIPTION, first_units};

const NO_ARTICLE: &str = "The model answered with something other than an article. Try again.";
const EMPTY: &str = "The model returned an empty article. Try again.";
const TOO_LONG: &str = "The model returned an article past the length limit.";

/// The article a model wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Written {
    pub(crate) title: String,
    pub(crate) meta_description: String,
    pub(crate) markdown: String,
}

/// Reads the article, or says what is wrong with the answer.
pub(crate) fn article_of(reply: &str) -> Result<Written, &'static str> {
    let read: Value = serde_json::from_str(reply).map_err(|_| NO_ARTICLE)?;
    let text = |name: &str| trim(read[name].as_str().unwrap_or_default());
    let title = without_marks(text("title"));
    let markdown = text("markdown");
    if title.is_empty() || markdown.is_empty() {
        return Err(EMPTY);
    }
    if utf16_units(markdown) > MARKDOWN {
        return Err(TOO_LONG);
    }
    Ok(Written {
        title: first_units(title, ARTICLE_TITLE).to_owned(),
        meta_description: first_units(text("metaDescription"), META_DESCRIPTION).to_owned(),
        markdown: markdown.to_owned(),
    })
}

/// A title some models mark as a heading.
fn without_marks(title: &str) -> &str {
    let bare = title.trim_start_matches('#');
    if bare.len() == title.len() {
        return title;
    }
    bare.trim_start_matches(is_space)
}
