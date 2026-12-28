// SPDX-License-Identifier: Apache-2.0
//! Structured data for a page, made from the fields of a form, with every problem search engines would find in it.
//!
//! The fields may hold anything: a field that is no text is read as the text people always got from it, and rows left
//! blank are skipped but keep their number. The members stand in the order the old tool wrote them, because people
//! paste the text as it is. The cases in `tests/golden/public-tools` prove both.

mod article;
mod checks;
mod faq;
mod fields;
mod json;
mod question_page;

use serde::Serialize;
use serde_json::Value;

pub use checks::{Issue, Severity};
pub use json::JsonLd;

/// Structured data and what is wrong with it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StructuredData {
    /// The data.
    pub json: JsonLd,
    /// The same as text to paste, with two spaces for each level.
    pub text: String,
    /// The text inside a script tag. Nothing in it can close the tag or open a comment.
    pub script: String,
    /// Its problems, in the order of the fields.
    pub issues: Vec<Issue>,
}

/// Why nothing was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    /// There is no such kind.
    #[error("Choose a structured data kind: article, faq or qa.")]
    UnknownKind,
    /// The fields are no object.
    #[error("Send the structured data fields as a JSON object.")]
    NoFields,
}

/// Makes the structured data of a kind: `article`, `faq` or `qa`.
///
/// # Errors
///
/// Another kind, or fields that are no object.
pub fn structured_data(kind: &str, fields: &Value) -> Result<StructuredData, Refused> {
    let build = match kind {
        "article" => article::build,
        "faq" => faq::build,
        "qa" => question_page::build,
        _ => return Err(Refused::UnknownKind),
    };
    if !fields.is_object() {
        return Err(Refused::NoFields);
    }
    let mut issues = checks::Issues::default();
    let json = build(fields, &mut issues);
    let text = json.to_text();
    Ok(StructuredData {
        script: script_tag(&text),
        issues: issues.found,
        json,
        text,
    })
}

/// `</` and `<!--` are written so that they stay the same JSON and mean nothing to a page.
fn script_tag(text: &str) -> String {
    let safe = text.replace("</", "<\\/").replace("<!--", "\\u003c!--");
    format!("<script type=\"application/ld+json\">\n{safe}\n</script>")
}
